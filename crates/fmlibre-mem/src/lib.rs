//! Access to another process's memory on Windows and macOS.
//!
//! This crate knows nothing about Football Manager. It finds and opens
//! processes, lists their modules and memory regions, reads bytes and parses
//! module headers (PE on Windows, Mach-O on macOS) straight from the target's
//! memory. It writes only through [`Process::write_bytes`], on a process opened
//! for writing, and only into heap data: never into a module's code or data.
//!
//! macOS opens another process's memory only to a debugger, and only when the process
//! allows it, which the game does not. The game hands its memory over itself instead,
//! through the small library of `fmlibre-bridge` that it loads at start; [`bridge`] is
//! what the two sides say to each other.

#![cfg(any(windows, target_os = "macos"))]

mod error;
mod module;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

pub use error::{Error, Result};
#[cfg(target_os = "macos")]
pub use macos::{
    MachImage, MachSection, Process, ProcessEntry, Region, Segment, bridge, find_processes, is_apple_silicon,
    is_current_process_elevated, list_modules, region_at, regions, touched,
};
pub use module::Module;
#[cfg(windows)]
pub use windows::{
    Export, PeImage, Process, ProcessEntry, Region, Section, find_processes, is_current_process_elevated, list_modules,
    region_at, regions, thread_stacks, touched,
};

/// Whether `p` looks like a user-mode pointer: 8-byte aligned and inside the
/// canonical user address range of a 64-bit process, on Windows and on macOS alike.
pub fn is_user_pointer(p: u64) -> bool {
    p.is_multiple_of(8) && (0x1_0000..0x7FFF_FFFF_0000).contains(&p)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    /// The one question of a process whose answer comes in other units on every system.
    #[test]
    fn processor_time_is_counted_in_time() {
        let process = Process::open_read(std::process::id()).expect("open this process");
        let before = process.cpu_time().expect("its time so far");
        let started = Instant::now();
        let mut sum = 0u64;
        while started.elapsed() < Duration::from_millis(300) {
            sum = std::hint::black_box(sum.wrapping_mul(31).wrapping_add(7));
        }
        let used = process.cpu_time().expect("its time now") - before;
        // At least what this thread was let run, on a busy machine too, and no more than every core at work.
        let cores = std::thread::available_parallelism().map_or(1, usize::from) as u32;
        assert!(used >= Duration::from_millis(60), "{used:?}");
        assert!(used <= started.elapsed() * (cores + 1), "{used:?} on {cores} cores");
    }
}
