//! The app's own memory, watched by the watchdog thread (`worker`). 2026-12-05: the app grew to
//! 26.7 GB in 15 minutes until macOS ran out and it was killed, leaving nothing in `crash.log`.
//! Now its growth is in the trail and, from `WARN_FROM`, a warning with the trail goes to
//! `crash.log` and the status bar says so, while there is still time to save.
use std::sync::atomic::{AtomicU64, Ordering};

/// Past this the app is far beyond any show's need (a busy show sits under 1 GB): warn.
const WARN_FROM: u64 = 4 << 30;

/// Growth this large since the last note is noted, so the trail shows when it grew.
const NOTE_EVERY: u64 = 512 << 20;

/// The size last warned about, 0 before any: the status bar's line.
static WARNED: AtomicU64 = AtomicU64::new(0);

/// The bytes last warned about, if the app has passed `WARN_FROM`.
pub fn warned() -> Option<u64> {
    Some(WARNED.load(Ordering::Relaxed)).filter(|bytes| *bytes > 0)
}

/// Gigabytes with one decimal, as the status bar and the log say them.
pub fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64)
}

/// The watchdog's memory of what it has said.
#[derive(Default)]
pub(crate) struct Guard {
    noted: u64,
    warned: u64,
}

/// What one look has to say.
#[derive(Debug, PartialEq)]
pub(crate) enum Said {
    Note(String),
    Warn(String),
}

impl Guard {
    /// One look at the app holding `bytes`: a warning at `WARN_FROM` and each doubling past it, a
    /// note each `NOTE_EVERY` of growth.
    pub(crate) fn look(&mut self, bytes: u64) -> Option<Said> {
        if bytes >= WARN_FROM.max(self.warned * 2) {
            (self.warned, self.noted) = (bytes, bytes);
            WARNED.store(bytes, Ordering::Relaxed);
            let heap =
                heap().map_or_else(String::new, |heap| format!("; {} of it on the CPU heap, the rest GPU and system buffers", gb(heap)));
            return Some(Said::Warn(format!("the app holds {} of memory and grows{heap}", gb(bytes))));
        }
        if bytes >= self.noted + NOTE_EVERY {
            self.noted = bytes;
            return Some(Said::Note(format!("the app holds {} of memory", gb(bytes))));
        }
        None
    }
}

/// What the system counts against the app: macOS's footprint (what Activity Monitor shows,
/// GPU memory included), Windows' private bytes, Linux's resident set.
#[cfg(target_os = "macos")]
pub fn held() -> Option<u64> {
    /// The C struct rusage_info_v0 of sys/resource.h.
    #[repr(C)]
    #[derive(Default)]
    struct Usage {
        uuid: [u8; 16],
        user_time: u64,
        system_time: u64,
        pkg_idle_wakeups: u64,
        interrupt_wakeups: u64,
        pageins: u64,
        wired_size: u64,
        resident_size: u64,
        phys_footprint: u64,
        start: u64,
        exit: u64,
    }
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut Usage) -> i32;
    }
    let mut usage = Usage::default();
    // SAFETY: flavor 0 (RUSAGE_INFO_V0) fills exactly a `Usage`
    let read = unsafe { proc_pid_rusage(std::process::id() as i32, 0, &mut usage) };
    (read == 0).then_some(usage.phys_footprint)
}

/// The bytes the CPU heap hands out: what the app's own code holds, so the warning says whether a
/// growth is ours (a queue, a cache) or GPU memory. shortcut: macOS only, add the others' when one grows there.
#[cfg(target_os = "macos")]
fn heap() -> Option<u64> {
    /// The C struct mstats of malloc/malloc.h.
    #[repr(C)]
    struct Stats {
        bytes_total: usize,
        chunks_used: usize,
        bytes_used: usize,
        chunks_free: usize,
        bytes_free: usize,
    }
    unsafe extern "C" {
        fn mstats() -> Stats;
    }
    // SAFETY: reads the malloc zones' counts, no arguments
    Some(unsafe { mstats() }.bytes_used as u64)
}

#[cfg(not(target_os = "macos"))]
fn heap() -> Option<u64> {
    None
}

#[cfg(windows)]
pub fn held() -> Option<u64> {
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // SAFETY: all-zero is a valid PROCESS_MEMORY_COUNTERS_EX, and `cb` tells the call it is the long one
    let mut counters: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
    counters.cb = size;
    // SAFETY: the current process's pseudo handle, and a buffer of the size given
    let read = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(), size) };
    (read != 0).then_some(counters.PrivateUsage as u64)
}

#[cfg(target_os = "linux")]
pub fn held() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
pub fn held() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guard_notes_growth_and_warns_at_each_doubling() {
        let mut guard = Guard::default();
        assert_eq!(guard.look(300 << 20), None);
        assert!(matches!(guard.look(600 << 20), Some(Said::Note(_))));
        assert_eq!(guard.look(700 << 20), None);
        let Some(Said::Warn(warning)) = guard.look(5 << 30) else { panic!("no warning at 5 GB") };
        assert!(warning.starts_with("the app holds 5.0 GB of memory and grows"), "{warning}");
        assert!(matches!(guard.look(6 << 30), Some(Said::Note(_))));
        assert!(matches!(guard.look(10 << 30), Some(Said::Warn(_))));
        assert_eq!(warned(), Some(10 << 30));
    }

    #[test]
    fn this_process_reads_its_own_memory() {
        let bytes = held().expect("read the process's memory");
        assert!(bytes > 1 << 20 && bytes < 64 << 30, "{bytes}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_large_allocation_shows_on_the_heap() {
        let before = heap().expect("read the heap");
        let kept = vec![1u8; 256 << 20];
        let after = heap().expect("read the heap");
        assert!(after >= before + (200 << 20), "{before} → {after}");
        drop(kept);
    }
}
