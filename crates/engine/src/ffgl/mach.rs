//! Handing IOSurfaces to a helper as mach ports. The helper checks in a receive port under a
//! service name only this app and its helper know (`service_name`); the app looks it up and sends
//! every surface of one size in one message. Tried 2026-12-04: a surface's id alone is not found
//! by another process unless the surface was made `kIOSurfaceIsGlobal`, deprecated and readable
//! by any process, while a port reaches only the process it is sent to.
use mach2::bootstrap::{bootstrap_check_in, bootstrap_look_up, bootstrap_port};
use mach2::kern_return::KERN_SUCCESS;
use mach2::mach_port::mach_port_deallocate;
use mach2::message::*;
use mach2::port::{MACH_PORT_NULL, mach_port_t};
use mach2::traps::mach_task_self;
use objc2_core_foundation::CFRetained;
use objc2_io_surface::IOSurfaceRef;
use std::ffi::CString;
use std::time::{Duration, Instant};

/// Most surfaces one message carries: `SLOTS` in and `SLOTS` out.
const MOST: usize = 2 * super::SLOTS;

#[repr(C)]
struct Message {
    header: mach_msg_header_t,
    body: mach_msg_body_t,
    ports: [mach_msg_port_descriptor_t; MOST],
}

#[repr(C)]
struct Received {
    message: Message,
    trailer: mach_msg_trailer_t,
}

/// A service name for helper `number` of this process, unique while it runs.
pub(super) fn service_name(number: u64) -> String {
    format!("com.fraktvred.fraktvlizer.ffgl.{}.{number}", std::process::id())
}

/// The helper's side: a receive port checked in under `name`.
pub(super) struct Inbox(mach_port_t);

impl Inbox {
    pub(super) fn check_in(name: &str) -> Result<Inbox, String> {
        let name = CString::new(name).map_err(|_| "a bad service name")?;
        let mut port = MACH_PORT_NULL;
        // SAFETY: a nul-terminated name and a place for the port
        let done = unsafe { bootstrap_check_in(bootstrap_port, name.as_ptr(), &mut port) };
        if done != KERN_SUCCESS {
            return Err(format!("could not check in for the app's pictures ({done})"));
        }
        Ok(Inbox(port))
    }

    /// Waits up to `within` for the app's next message of `count` surfaces.
    pub(super) fn receive(&self, count: usize, within: Duration) -> Result<Vec<CFRetained<IOSurfaceRef>>, String> {
        // SAFETY: zeroed is a valid empty message buffer
        let mut received: Received = unsafe { std::mem::zeroed() };
        let timeout = within.as_millis().min(u32::MAX as u128) as u32;
        // SAFETY: the buffer is as large as said; the port is this inbox's receive right
        let done = unsafe {
            mach_msg(
                &mut received.message.header,
                MACH_RCV_MSG | MACH_RCV_TIMEOUT,
                0,
                size_of::<Received>() as u32,
                self.0,
                timeout,
                MACH_PORT_NULL,
            )
        };
        if done != MACH_MSG_SUCCESS {
            return Err(format!("the app's pictures did not arrive ({done:#x})"));
        }
        let ports = &received.message.ports[..(received.message.body.msgh_descriptor_count as usize).min(MOST)];
        let surfaces: Vec<_> = ports
            .iter()
            .filter_map(|port| {
                let surface = IOSurfaceRef::lookup_from_mach_port(port.name);
                // SAFETY: the right came with the message and is ours to drop once looked up
                unsafe { mach_port_deallocate(mach_task_self(), port.name) };
                surface
            })
            .collect();
        if surfaces.len() != count {
            return Err(format!("{} of {count} pictures arrived", surfaces.len()));
        }
        Ok(surfaces)
    }
}

/// The app's side: a send right to a helper's inbox.
pub(super) struct Outbox(mach_port_t);

impl Outbox {
    /// Looks the helper's inbox up, waiting up to `within` for it to check in.
    pub(super) fn look_up(name: &str, within: Duration) -> Result<Outbox, String> {
        let name = CString::new(name).map_err(|_| "a bad service name")?;
        let start = Instant::now();
        loop {
            let mut port = MACH_PORT_NULL;
            // SAFETY: a nul-terminated name and a place for the port
            if unsafe { bootstrap_look_up(bootstrap_port, name.as_ptr(), &mut port) } == KERN_SUCCESS {
                return Ok(Outbox(port));
            }
            if start.elapsed() > within {
                return Err("the plugin's helper did not start".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Sends `surfaces` (at most `MOST`) in one message.
    pub(super) fn send(&self, surfaces: &[&IOSurfaceRef]) -> Result<(), String> {
        assert!(surfaces.len() <= MOST, "one message carries at most {MOST} surfaces");
        // SAFETY: zeroed is a valid empty message
        let mut message: Message = unsafe { std::mem::zeroed() };
        for (at, surface) in surfaces.iter().enumerate() {
            // a new send right, moved into the message
            message.ports[at] = mach_msg_port_descriptor_t::new(surface.create_mach_port(), MACH_MSG_TYPE_MOVE_SEND);
        }
        message.body.msgh_descriptor_count = surfaces.len() as u32;
        message.header.msgh_bits = MACH_MSGH_BITS(MACH_MSG_TYPE_COPY_SEND, 0) | MACH_MSGH_BITS_COMPLEX;
        message.header.msgh_size = size_of::<Message>() as u32;
        message.header.msgh_remote_port = self.0;
        // SAFETY: a complete message to a send right this outbox holds; a timeout so a helper that
        // stopped reading never holds the caller
        let done = unsafe {
            mach_msg(
                &mut message.header,
                MACH_SEND_MSG | MACH_SEND_TIMEOUT,
                message.header.msgh_size,
                0,
                MACH_PORT_NULL,
                1000,
                MACH_PORT_NULL,
            )
        };
        if done != MACH_MSG_SUCCESS {
            // the rights were not moved: drop them here
            for port in &message.ports[..surfaces.len()] {
                // SAFETY: each is a send right made above
                unsafe { mach_port_deallocate(mach_task_self(), port.name) };
            }
            return Err(format!("the pictures could not be sent to the plugin ({done:#x})"));
        }
        Ok(())
    }
}

impl Drop for Outbox {
    fn drop(&mut self) {
        // SAFETY: the send right is this outbox's own
        unsafe { mach_port_deallocate(mach_task_self(), self.0) };
    }
}
