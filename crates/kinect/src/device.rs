//! The depth processor (USB 045E:097C) and its command set, over `nusb`.
//!
//! The depth camera is a vendor interface no operating system claims, so it is driven from user space:
//! a command is a 20-byte header (plus up to 128 bytes of arguments) out on 0x02, an optional payload
//! in on 0x81, then a 16-byte response carrying the command's own transaction id. Frames stream in on
//! 0x83. The command numbers are the SDK's (`src/depth_mcu/depthcommands.h`) as OpenK4A carries them.

use std::fmt;
use std::time::{Duration, Instant};

use nusb::MaybeFuture;
use nusb::transfer::{Buffer, Bulk, In, Out};

use crate::frame::Mode;

const VENDOR: u16 = 0x045E;
const DEPTH_PRODUCT: u16 = 0x097C;
/// The colour camera, a UVC webcam the system drives; it carries the depth camera's serial number.
const COLOUR_PRODUCT: u16 = 0x097D;
const INTERFACE: u8 = 0;
const COMMAND_OUT: u8 = 0x02;
const COMMAND_IN: u8 = 0x81;
const STREAM_IN: u8 = 0x83;

const PACKET_TYPE: u32 = 0x0602_2009;
const PACKET_TYPE_RESPONSE: u32 = 0x0A6F_E000;
const RESPONSE_BYTES: usize = 16;
/// The MCU ends a transfer with a zero-length packet, so an empty read is read again, this often.
const READ_ATTEMPTS: usize = 16;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);

const CMD_START: u32 = 0x09;
const CMD_STOP: u32 = 0x0A;
const CMD_NV_DATA_GET: u32 = 0x22;
const CMD_MODE_SET: u32 = 0xE1;
const CMD_STREAM_START: u32 = 0xF1;
const CMD_STREAM_STOP: u32 = 0xF2;
const CMD_FPS_SET: u32 = 0x103;
const CMD_READ_CALIBRATION_DATA: u32 = 0x111;
const CALIBRATION_JSON_CAPACITY: usize = 64 * 1024;
/// NV tag of the IR sensor's calibration block, which the depth tables are built from (~500 kB).
const NV_IR_SENSOR_CALIBRATION: u32 = 2;
const CALIBRATION_BLOCK_CAPACITY: usize = 2 * 1024 * 1024;

/// Frames read ahead: one is with the caller while the others fill, so the decode runs under the transfer.
const FRAMES_AHEAD: usize = 3;

/// The most one stream read asks for. nusb turns on WinUSB's RAW_IO for IN pipes, and RAW_IO refuses a read
/// past the pipe's maximum transfer size (2 MiB on the Kinect's stream, measured 2026-12-05) with error 1;
/// every depth mode's frame is larger. A frame ends on a short packet, so it is read in pieces and put back
/// together. Elsewhere one read takes a whole frame.
#[cfg(windows)]
const MOST_PER_READ: usize = 2 * 1024 * 1024;
#[cfg(not(windows))]
const MOST_PER_READ: usize = usize::MAX;

#[derive(Debug)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// The bytes each stream read asks for in `mode`: whole USB packets, so only a frame's last read comes back short.
// off Windows `MOST_PER_READ` is `usize::MAX`, which clippy sees as a min that does nothing
#[cfg_attr(not(windows), allow(clippy::unnecessary_min_or_max))]
fn read_bytes(mode: Mode) -> usize {
    mode.transfer_bytes().min(MOST_PER_READ)
}

fn usb(what: &str, error: impl fmt::Display) -> Error {
    Error(format!("{what}: {error}"))
}

/// An opened Azure Kinect depth camera.
pub struct Kinect {
    out: nusb::Endpoint<Bulk, Out>,
    command_in: nusb::Endpoint<Bulk, In>,
    stream: nusb::Endpoint<Bulk, In>,
    transaction: u32,
    streaming: Option<Mode>,
    /// The pieces of the frame coming in, where a frame takes more than one read (`MOST_PER_READ`).
    pieces: Vec<u8>,
}

/// Where a Kinect's colour camera is for ffmpeg (`Kinect::colour_camera`).
#[derive(Clone, Debug, PartialEq)]
pub enum ColourCameraAt {
    /// The how-manyth camera named as every Kinect's colour camera is, from 0 (macOS, Windows).
    Nth(usize),
    /// Its /dev/video node (Linux).
    Node(String),
}

/// The serial numbers of the Kinect parts with `product` plugged in, without opening them.
fn serials_of(product: u16) -> Vec<String> {
    let Ok(list) = nusb::list_devices().wait() else { return Vec::new() };
    list.filter(|d| d.vendor_id() == VENDOR && d.product_id() == product)
        .map(|d| d.serial_number().unwrap_or_default().to_string())
        .collect()
}

/// The first video node under the USB device at sysfs path `device`: a UVC camera's picture, the next
/// node being its metadata.
#[cfg(target_os = "linux")]
fn video_node(device: &std::path::Path) -> Option<String> {
    let device = device.canonicalize().ok()?;
    let mut nodes: Vec<String> = std::fs::read_dir("/sys/class/video4linux")
        .ok()?
        .flatten()
        .filter(|entry| entry.path().join("device").canonicalize().is_ok_and(|path| path.starts_with(&device)))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    // video10 after video9
    nodes.sort_by_key(|name| (name.len(), name.clone()));
    nodes.first().map(|name| format!("/dev/{name}"))
}

impl Kinect {
    /// The serial numbers of the depth cameras plugged in, without opening them, in the system's order.
    /// shortcut: a Kinect whose serial the system did not read at enumeration (Windows can leave it to
    /// a request) is listed as "" and only opened as the first; ask the opened device for its serial
    /// string if two Kinects show up so on Windows.
    pub fn serials() -> Vec<String> {
        serials_of(DEPTH_PRODUCT)
    }

    /// The serial numbers of the Kinects whose colour cameras are plugged in, as `serials`.
    pub fn colour_serials() -> Vec<String> {
        serials_of(COLOUR_PRODUCT)
    }

    /// Where the colour camera of the Kinect with serial number `serial` is for ffmpeg; None where it is
    /// not plugged in. AVFoundation and DirectShow give every Kinect's colour camera one name and ffmpeg
    /// does not take AVFoundation's unique ID (it read "0x…" as camera 0), so there it is the how-manyth
    /// of them; on Linux its own /dev/video node.
    /// shortcut: the how-manyth counts in USB location order (macOS) or the order USB lists them, taken to
    /// be the order the camera list has them; with one Kinect it is always right. Check it with two.
    pub fn colour_camera(serial: &str) -> Option<ColourCameraAt> {
        let list = nusb::list_devices().wait().ok()?;
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut colours: Vec<nusb::DeviceInfo> = list.filter(|d| d.vendor_id() == VENDOR && d.product_id() == COLOUR_PRODUCT).collect();
        #[cfg(target_os = "macos")]
        colours.sort_by_key(|d| d.location_id());
        let nth = colours.iter().position(|d| d.serial_number() == Some(serial))?;
        #[cfg(target_os = "linux")]
        return video_node(colours[nth].sysfs_path()).map(ColourCameraAt::Node);
        #[cfg(not(target_os = "linux"))]
        Some(ColourCameraAt::Nth(nth))
    }

    /// Opens the depth camera with serial number `serial`, or the first attached for None.
    pub fn open(serial: Option<&str>) -> Result<Kinect, Error> {
        let info = nusb::list_devices()
            .wait()
            .map_err(|e| usb("listing USB devices", e))?
            .find(|d| d.vendor_id() == VENDOR && d.product_id() == DEPTH_PRODUCT && serial.is_none_or(|s| d.serial_number() == Some(s)))
            .ok_or_else(|| match serial {
                Some(serial) => Error(format!("the Azure Kinect {serial} is not plugged in")),
                None => Error("no Azure Kinect is plugged in".into()),
            })?;
        let device = info.open().wait().map_err(|e| usb("opening the Kinect", e))?;
        if device.speed().is_some_and(|speed| speed < nusb::Speed::Super) {
            return Err(Error("the Kinect is on a USB 2 port or cable: depth needs USB 3".into()));
        }
        let interface = device.claim_interface(INTERFACE).wait().map_err(|e| usb("claiming the Kinect's depth interface", e))?;
        let out = interface.endpoint::<Bulk, Out>(COMMAND_OUT).map_err(|e| usb("command endpoint", e))?;
        let command_in = interface.endpoint::<Bulk, In>(COMMAND_IN).map_err(|e| usb("response endpoint", e))?;
        let stream = interface.endpoint::<Bulk, In>(STREAM_IN).map_err(|e| usb("stream endpoint", e))?;
        Ok(Kinect { out, command_in, stream, transaction: 0, streaming: None, pieces: Vec::new() })
    }

    /// The device's calibration document (JSON: the lenses and where they sit), which `Decoder::new` takes.
    pub fn calibration_json(&mut self) -> Result<String, Error> {
        let mut json = vec![0; CALIBRATION_JSON_CAPACITY];
        let read = self.command(CMD_READ_CALIBRATION_DATA, &[], Some(&mut json))?;
        json.truncate(read);
        // the document ends in NUL padding
        while json.last() == Some(&0) {
            json.pop();
        }
        String::from_utf8(json).map_err(|_| Error("the Kinect's calibration document is not text".into()))
    }

    /// Starts streaming `mode` at `fps` and hands back the device's calibration block, which `Decoder::new` takes.
    pub fn start(&mut self, mode: Mode, fps: u32) -> Result<Vec<u8>, Error> {
        self.stop();
        // A session that was killed left the sensor streaming; the SDK stops before it starts for the same reason.
        let _ = self.command(CMD_STREAM_STOP, &[], None);
        let _ = self.command(CMD_STOP, &[], None);
        self.command(CMD_MODE_SET, &mode.sensor_mode().to_le_bytes(), None).map_err(|e| Error(format!("setting {mode:?}: {e}")))?;
        // The block reads only while the sensor is powered for a mode, hence after the mode and before the stream.
        let mut block = vec![0; CALIBRATION_BLOCK_CAPACITY];
        let read = self.command(CMD_NV_DATA_GET, &NV_IR_SENSOR_CALIBRATION.to_le_bytes(), Some(&mut block))?;
        if read == 0 {
            return Err(Error("the Kinect sent an empty calibration block".into()));
        }
        block.truncate(read);
        self.command(CMD_FPS_SET, &fps.to_le_bytes(), None).map_err(|e| Error(format!("{fps} fps in {mode:?}: {e}")))?;
        self.command(CMD_START, &[], None)?;
        if let Err(e) = self.command(CMD_STREAM_START, &[], None) {
            let _ = self.command(CMD_STOP, &[], None);
            return Err(e);
        }
        self.streaming = Some(mode);
        self.pieces.clear();
        let read = read_bytes(mode);
        while self.stream.pending() < FRAMES_AHEAD * mode.transfer_bytes().div_ceil(read) {
            let buffer = self.stream.allocate(read);
            self.stream.submit(buffer);
        }
        Ok(block)
    }

    /// Waits up to `timeout` for the next whole frame and lends it to `use_frame`.
    /// `Ok(None)` when none came in time or one came back short (it happens, and the next is fine).
    pub fn next_frame<R>(&mut self, timeout: Duration, use_frame: impl FnOnce(&[u8]) -> R) -> Result<Option<R>, Error> {
        let Some(mode) = self.streaming else { return Err(Error("the Kinect is not streaming".into())) };
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Some(completion) = self.stream.wait_next_complete(left) else { return Ok(None) };
            let mut buffer = completion.buffer;
            if let Err(e) = completion.status {
                self.pieces.clear();
                return Err(usb("reading a depth frame", e));
            }
            // a read that came back short holds the frame's last packet
            let ends = buffer.len() < buffer.requested_len();
            let whole = ends && self.pieces.is_empty();
            if !whole {
                self.pieces.extend_from_slice(&buffer);
                if self.pieces.len() > mode.transfer_bytes() {
                    // a frame's end went missing: drop what came, the next short read ends a frame too short to use
                    self.pieces.clear();
                }
            }
            if ends {
                let frame: &[u8] = if whole { &buffer } else { &self.pieces };
                let result = (frame.len() >= mode.frame_bytes()).then(|| use_frame(&frame[..mode.frame_bytes()]));
                self.pieces.clear();
                buffer.clear();
                buffer.set_requested_len(read_bytes(mode));
                self.stream.submit(buffer);
                return Ok(result);
            }
            buffer.clear();
            buffer.set_requested_len(read_bytes(mode));
            self.stream.submit(buffer);
        }
    }

    /// Stops the stream; also done on drop.
    pub fn stop(&mut self) {
        if self.streaming.take().is_none() {
            return;
        }
        let _ = self.command(CMD_STREAM_STOP, &[], None);
        let _ = self.command(CMD_STOP, &[], None);
        self.stream.cancel_all();
        while self.stream.pending() > 0 && self.stream.wait_next_complete(COMMAND_TIMEOUT).is_some() {}
        self.pieces.clear();
    }

    /// One command transaction. Returns the bytes read into `payload`.
    fn command(&mut self, command: u32, arguments: &[u8], payload: Option<&mut [u8]>) -> Result<usize, Error> {
        let id = self.transaction;
        self.transaction = self.transaction.wrapping_add(1);
        let payload_size = payload.as_ref().map_or(0, |p| p.len()) as u32;
        let mut packet = Buffer::new(20 + arguments.len());
        for word in [PACKET_TYPE, id, payload_size, command, 0] {
            packet.extend_from_slice(&word.to_le_bytes());
        }
        packet.extend_from_slice(arguments);
        self.out.transfer_blocking(packet, COMMAND_TIMEOUT).status.map_err(|e| usb(&format!("command {command:#x}"), e))?;

        let mut read = 0;
        if let Some(payload) = payload {
            let got = self.read(payload.len())?;
            read = got.len().min(payload.len());
            payload[..read].copy_from_slice(&got[..read]);
        }
        // A response for an earlier, abandoned command can still be queued: skip those.
        for _ in 0..3 {
            let response = self.read(RESPONSE_BYTES)?;
            if response.len() != RESPONSE_BYTES {
                return Err(Error(format!("command {command:#x}: a {}-byte response", response.len())));
            }
            let word = |i: usize| u32::from_le_bytes(response[i * 4..i * 4 + 4].try_into().unwrap());
            if word(0) == PACKET_TYPE_RESPONSE && word(1) == id {
                return match word(2) {
                    0 => Ok(read),
                    status => Err(Error(format!("command {command:#x} refused with status {status}"))),
                };
            }
        }
        Err(Error(format!("command {command:#x}: no response carried its id")))
    }

    /// Reads one transfer of up to `len` bytes from the response endpoint, past zero-length packets.
    fn read(&mut self, len: usize) -> Result<Vec<u8>, Error> {
        let packet = self.command_in.max_packet_size();
        let requested = len.div_ceil(packet).max(1) * packet;
        for _ in 0..READ_ATTEMPTS {
            let completion = self.command_in.transfer_blocking(Buffer::new(requested), COMMAND_TIMEOUT);
            completion.status.map_err(|e| usb("reading from the Kinect", e))?;
            if !completion.buffer.is_empty() {
                return Ok(completion.buffer.into_vec());
            }
        }
        Ok(Vec::new())
    }
}

impl Drop for Kinect {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    /// With a Kinect plugged in: its colour camera is found by the depth camera's serial, without opening
    /// either. Run alone with `--ignored --nocapture`.
    #[test]
    #[ignore = "needs an Azure Kinect"]
    fn the_colour_camera_is_found_by_serial() {
        let serial = super::Kinect::serials().into_iter().next().expect("a Kinect is plugged in");
        assert!(super::Kinect::colour_serials().contains(&serial), "its colour camera carries the depth camera's serial");
        let camera = super::Kinect::colour_camera(&serial);
        println!("colour camera of {serial}: {camera:?}");
        if cfg!(any(target_os = "macos", target_os = "linux")) {
            assert!(camera.is_some());
        }
    }
}
