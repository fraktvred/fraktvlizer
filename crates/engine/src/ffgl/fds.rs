//! Handing the shared pictures' file descriptors to a helper on Linux, as `mach.rs` hands ports on
//! macOS: the helper listens on a Unix socket at a path only this app and its helper know (in
//! `XDG_RUNTIME_DIR`, the user's own folder, where there is one), the app connects, each side checks
//! the other is who it should be (the helper's parent, the app's child), and every picture of one
//! size goes in one message (`SCM_RIGHTS`, which gives the helper descriptors of its own).
use std::cell::OnceCell;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Most descriptors one message carries: `SLOTS` in and `SLOTS` out.
const MOST: usize = 2 * super::SLOTS;

/// The socket's path for helper `number` of this process, unique while it runs.
pub(super) fn service_name(number: u64) -> String {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|folder| folder.is_dir());
    let folder = folder.unwrap_or_else(std::env::temp_dir);
    folder.join(format!("fraktvlizer-ffgl-{}-{number}.sock", std::process::id())).to_string_lossy().into_owned()
}

/// The process at the other end of `stream`.
fn peer(stream: &UnixStream) -> Option<u32> {
    // SAFETY: zeroed is a valid `ucred` to be filled
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut length = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: a connected Unix socket and room for its peer's credentials
    let done =
        unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut credentials).cast(), &mut length) };
    (done == 0).then_some(credentials.pid as u32)
}

/// Room for `count` descriptors' control message, as whole `u64`s so the header is aligned.
fn control_room(count: usize) -> Vec<u64> {
    // SAFETY: arithmetic only
    let bytes = unsafe { libc::CMSG_SPACE((count * size_of::<RawFd>()) as u32) } as usize;
    vec![0; bytes.div_ceil(size_of::<u64>())]
}

/// The helper's side: the listening socket, and the app once it connected.
pub(super) struct Inbox {
    listener: UnixListener,
    path: PathBuf,
    app: OnceCell<UnixStream>,
}

impl Inbox {
    /// Listens at `path` (from `service_name`), readable by this user alone.
    pub(super) fn check_in(path: &str) -> Result<Inbox, String> {
        use std::os::unix::fs::PermissionsExt;
        let path = PathBuf::from(path);
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).map_err(|e| format!("could not listen for the app's pictures ({e})"))?;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        Ok(Inbox { listener, path, app: OnceCell::new() })
    }

    /// The app's connection, waiting up to `within` for it: only this helper's parent is taken.
    fn app(&self, within: Duration) -> Result<&UnixStream, String> {
        if let Some(app) = self.app.get() {
            return Ok(app);
        }
        self.listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let start = Instant::now();
        // SAFETY: no arguments, no failure
        let parent = unsafe { libc::getppid() } as u32;
        let stream = loop {
            match self.listener.accept() {
                Ok((stream, _)) if peer(&stream) == Some(parent) => break stream,
                Ok(_) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && start.elapsed() < within => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => return Err(format!("the app did not connect for its pictures ({e})")),
            }
        };
        stream.set_nonblocking(false).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&self.path);
        Ok(self.app.get_or_init(|| stream))
    }

    /// Waits up to `within` for the app's next message of `count` descriptors.
    pub(super) fn receive(&self, count: usize, within: Duration) -> Result<Vec<OwnedFd>, String> {
        let app = self.app(within)?;
        app.set_read_timeout(Some(within)).map_err(|e| e.to_string())?;
        let mut byte = [0u8; 1];
        let mut part = libc::iovec { iov_base: byte.as_mut_ptr().cast(), iov_len: 1 };
        let mut control = control_room(MOST);
        // SAFETY: zeroed is an empty message header, filled in below
        let mut message: libc::msghdr = unsafe { std::mem::zeroed() };
        message.msg_iov = &mut part;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = (control.len() * size_of::<u64>()) as _;
        // SAFETY: the header points at buffers as large as it says, alive for the call
        let got = unsafe { libc::recvmsg(app.as_raw_fd(), &mut message, libc::MSG_CMSG_CLOEXEC) };
        if got <= 0 {
            return Err(format!("the app's pictures did not arrive ({})", std::io::Error::last_os_error()));
        }
        let mut fds = Vec::new();
        // SAFETY: the control buffer as recvmsg filled it, walked with the kernel's own macros; each
        // descriptor in an SCM_RIGHTS message is this process's new one, owned here
        unsafe {
            let mut header = libc::CMSG_FIRSTHDR(&message);
            while !header.is_null() {
                if (*header).cmsg_level == libc::SOL_SOCKET && (*header).cmsg_type == libc::SCM_RIGHTS {
                    let data = libc::CMSG_DATA(header).cast::<RawFd>();
                    let length = (*header).cmsg_len as usize - libc::CMSG_LEN(0) as usize;
                    for at in 0..length / size_of::<RawFd>() {
                        fds.push(OwnedFd::from_raw_fd(data.add(at).read_unaligned()));
                    }
                }
                header = libc::CMSG_NXTHDR(&message, header);
            }
        }
        if message.msg_flags & libc::MSG_CTRUNC != 0 || fds.len() != count {
            return Err(format!("{} of {count} pictures arrived", fds.len()));
        }
        Ok(fds)
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The app's side: the connection to a helper's inbox.
pub(super) struct Outbox(UnixStream);

impl Outbox {
    /// Connects to the helper `child` at `path`, waiting up to `within` for it to listen.
    pub(super) fn look_up(path: &str, child: u32, within: Duration) -> Result<Outbox, String> {
        let start = Instant::now();
        loop {
            match UnixStream::connect(path) {
                Ok(stream) if peer(&stream) == Some(child) => return Ok(Outbox(stream)),
                Ok(_) => return Err("another program answered for the plugin's helper".into()),
                Err(_) if start.elapsed() < within => std::thread::sleep(Duration::from_millis(5)),
                Err(e) => return Err(format!("the plugin's helper did not start ({e})")),
            }
        }
    }

    /// Sends `fds` (at most `MOST`) in one message; the helper gets copies of its own.
    pub(super) fn send(&self, fds: &[BorrowedFd<'_>]) -> Result<(), String> {
        assert!(fds.len() <= MOST, "one message carries at most {MOST} descriptors");
        // a helper that stopped reading never holds the caller
        self.0.set_write_timeout(Some(Duration::from_secs(1))).map_err(|e| e.to_string())?;
        let mut byte = [fds.len() as u8];
        let mut part = libc::iovec { iov_base: byte.as_mut_ptr().cast(), iov_len: 1 };
        let mut control = control_room(fds.len());
        // SAFETY: zeroed is an empty message header, filled in below
        let mut message: libc::msghdr = unsafe { std::mem::zeroed() };
        message.msg_iov = &mut part;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        // SAFETY: arithmetic only
        message.msg_controllen = unsafe { libc::CMSG_SPACE((fds.len() * size_of::<RawFd>()) as u32) } as _;
        // SAFETY: the control buffer has room for one header and `fds`, written with the kernel's
        // own macros; the descriptors are open (borrowed) for the call
        let sent = unsafe {
            let header = libc::CMSG_FIRSTHDR(&message);
            (*header).cmsg_level = libc::SOL_SOCKET;
            (*header).cmsg_type = libc::SCM_RIGHTS;
            (*header).cmsg_len = libc::CMSG_LEN((fds.len() * size_of::<RawFd>()) as u32) as _;
            let data = libc::CMSG_DATA(header).cast::<RawFd>();
            for (at, fd) in fds.iter().enumerate() {
                data.add(at).write_unaligned(fd.as_raw_fd());
            }
            libc::sendmsg(self.0.as_raw_fd(), &message, libc::MSG_NOSIGNAL)
        };
        if sent <= 0 {
            return Err(format!("the pictures could not be sent to the plugin ({})", std::io::Error::last_os_error()));
        }
        Ok(())
    }
}
