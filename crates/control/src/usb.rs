//! DMX out of a USB interface that speaks the Enttec DMX USB Pro protocol (`enttec`): one named thread
//! per open device writes the newest universe it was handed. Sending never waits: a full queue drops
//! the frame (the next one carries the same lights); a write that fails is the status's error.
use crate::dmx::SharedDmxStatus;
use crate::{enttec, lock};
use std::io::Write;
use std::sync::mpsc::{SyncSender, sync_channel};

/// The serial ports this computer has, by the name `Usb::open` takes. Empty where none can be listed
/// (Linux without udev lists only what the kernel names under /dev).
pub fn serial_ports() -> Vec<String> {
    serialport::available_ports().map(|ports| ports.into_iter().map(|p| p.port_name).collect()).unwrap_or_default()
}

/// One open Enttec; dropping it closes the port.
pub struct Usb {
    out: SyncSender<[u8; 512]>,
}

/// The Enttec's own baud rate is ignored (USB), but the port needs one.
const BAUD: u32 = 115_200;

impl Usb {
    /// Open `path` and start its "dmx-usb" thread; a port that won't open says why in `status`.
    pub fn open(path: &str, status: SharedDmxStatus) -> Option<Usb> {
        let port = match serialport::new(path, BAUD).timeout(std::time::Duration::from_millis(100)).open() {
            Ok(port) => port,
            Err(e) => {
                lock(&status).error = Some(format!("USB {path}: {e}"));
                return None;
            }
        };
        let (out, frames) = sync_channel::<[u8; 512]>(2);
        let name = path.to_string();
        let started = std::thread::Builder::new().name("dmx-usb".into()).spawn(move || {
            let mut port = port;
            // a failed write ends the thread and closes the port, so `send` says so and the device can be
            // opened again (an Enttec unplugged and plugged back comes back at the same path)
            while let Ok(channels) = frames.recv() {
                let result = port.write_all(&enttec::send_dmx(&channels));
                let mut status = lock(&status);
                let way = format!("USB {name}");
                match result {
                    Ok(()) => {
                        status.sent += 1;
                        status.report(&way, None);
                    }
                    Err(e) => {
                        status.report(&way, Some(format!("{way}: {e}")));
                        break;
                    }
                }
            }
        });
        started.ok().map(|_| Usb { out })
    }

    /// Hand the universe on; never waits. False once the device failed and its thread ended.
    pub fn send(&self, channels: &[u8; 512]) -> bool {
        !matches!(self.out.try_send(*channels), Err(std::sync::mpsc::TrySendError::Disconnected(_)))
    }
}
