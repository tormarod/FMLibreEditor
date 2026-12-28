use std::mem::offset_of;
use std::ops::Range;
use std::sync::OnceLock;

use mach2::kern_return::{KERN_SUCCESS, kern_return_t};
use mach2::port::mach_port_t;
use mach2::task::task_info;
use mach2::task_info::{TASK_VM_INFO, task_vm_info};
use mach2::traps::mach_task_self;
use mach2::vm::{mach_vm_allocate, mach_vm_deallocate};
use mach2::vm_statistics::VM_FLAGS_ANYWHERE;
use mach2::vm_types::{mach_vm_address_t, mach_vm_size_t, natural_t};

use super::process::Process;
use crate::error::{Error, Result};
use crate::pages::{MemoryUse, PagePlace, page_size, parts_with_data, place_of};

/// The environment variable that has the pages the game never touched left out on macOS, set to anything but `0`. Off
/// without it until it has been measured on a Mac (see docs/recon/untouched-pages.md).
pub const LEAVE_UNTOUCHED: &str = "FMLIBRE_LEAVE_UNTOUCHED";

/// The larger of the pages' sizes: what is asked about begins and ends at one of these, whichever size the pages are.
const LARGE_PAGE: u64 = 0x4000;

/// The smaller of them.
const SMALL_PAGE: u64 = 0x1000;

/// The most bytes asked about at once.
const ASKED: u64 = 16 << 20;

/// The parts of `[start, end)`, private memory of `process`, that can hold anything but zeros. All of it, unless
/// [`LEAVE_UNTOUCHED`] is set: then all but the pages the process took and nobody has touched since. All of the range,
/// too, where macOS does not answer, or does not tell such pages of the editor's own.
pub fn touched(process: &Process, start: u64, end: u64) -> Vec<Range<u64>> {
    if start >= end {
        return Vec::new();
    }
    if !(leaves_untouched() && tells_untouched()) {
        return std::iter::once(start..end).collect();
    }
    let mut parts: Vec<Range<u64>> = Vec::new();
    let mut at = start;
    while at < end {
        // Up to a boundary of what is asked about at once, so that the next piece begins at a page of its own.
        let next = ((at / ASKED + 1) * ASKED).min(end);
        let found = match dispositions(process.task(), at, next) {
            Some((from, page, answers)) => parts_with_data(&answers, page, from, at..next),
            None => std::iter::once(at..next).collect(),
        };
        for part in found {
            match parts.last_mut() {
                Some(last) if last.end == part.start => last.end = part.end,
                _ => parts.push(part),
            }
        }
        at = next;
    }
    parts
}

/// The size of the pages of `process`, and where each of those `[start, end)` lies in is, without touching any. `None`
/// where macOS does not answer.
pub fn page_places(process: &Process, start: u64, end: u64) -> Option<(u64, Vec<PagePlace>)> {
    let (_, page, answers) = dispositions(process.task(), start, end)?;
    Some((page, answers.into_iter().map(place_of).collect()))
}

/// What macOS answers for each of the pages `[start, end)` lies in (`VM_PAGE_QUERY_*`), for the probe to show.
pub fn page_answers(process: &Process, start: u64, end: u64) -> Option<Vec<i32>> {
    dispositions(process.task(), start, end).map(|(_, _, answers)| answers)
}

/// `mach_vm_page_range_query` of `mach/mach_vm.h`: the task, the address, the bytes, where to put an `int` a page, and
/// the room there, in which it says how many it put.
type PageRangeQuery = unsafe extern "C" fn(
    mach_port_t,
    mach_vm_address_t,
    mach_vm_size_t,
    mach_vm_address_t,
    *mut mach_vm_size_t,
) -> kern_return_t;

/// The function above, looked up by its name, so that the editor starts on a macOS without it too.
fn page_range_query() -> Option<PageRangeQuery> {
    static FOUND: OnceLock<Option<PageRangeQuery>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let at = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"mach_vm_page_range_query".as_ptr()) };
        (!at.is_null()).then(|| unsafe { std::mem::transmute::<*mut libc::c_void, PageRangeQuery>(at) })
    })
}

/// Where the pages asked about begin, their size, and what macOS answers for each. The kernel looks them up in its own
/// records: in memory first, then among what its compressor has, there or on disk. That touches none of them.
/// `None` when it fails, as for a process whose pages are of another size than the editor's.
fn dispositions(task: mach_port_t, start: u64, end: u64) -> Option<(u64, u64, Vec<i32>)> {
    let query = page_range_query()?;
    let from = start & !(LARGE_PAGE - 1);
    let len = end.checked_sub(from)?.checked_next_multiple_of(LARGE_PAGE)?;
    // Room for the smaller pages: how many answers come says which size they are.
    let mut answers = vec![0i32; usize::try_from(len / SMALL_PAGE).ok()?];
    let mut count = answers.len() as mach_vm_size_t;
    let code = unsafe { query(task, from, len, answers.as_mut_ptr() as mach_vm_address_t, &mut count) };
    if code != KERN_SUCCESS {
        return None;
    }
    let page = page_size(len, count)?;
    answers.truncate(count as usize);
    // The rounding to the larger size can have added pages past the end.
    let skipped = (start - from) / page;
    let wanted = (end - from).div_ceil(page);
    Some((from + skipped * page, page, answers.get(skipped as usize..wanted as usize)?.to_vec()))
}

fn leaves_untouched() -> bool {
    static SET: OnceLock<bool> = OnceLock::new();
    *SET.get_or_init(|| std::env::var_os(LEAVE_UNTOUCHED).is_some_and(|value| !value.is_empty() && value != "0"))
}

/// Whether this macOS tells a page nobody has touched from one that holds something, tried once on two pages of the
/// editor's own. On Windows one of the two is also moved out of memory first. macOS moves no page out on request (it
/// refuses `MADV_PAGEOUT`), so that a compressed page is told from an untouched one is not tried here: only
/// `fmlibre-probe memory` shows it.
fn tells_untouched() -> bool {
    static TELLS: OnceLock<bool> = OnceLock::new();
    *TELLS.get_or_init(|| unsafe {
        let task = mach_task_self();
        let size = 2 * LARGE_PAGE;
        let mut own: mach_vm_address_t = 0;
        if mach_vm_allocate(task, &mut own, size, VM_FLAGS_ANYWHERE) != KERN_SUCCESS {
            return false;
        }
        for at in (own..own + LARGE_PAGE).step_by(SMALL_PAGE as usize) {
            (at as *mut u64).write_volatile(1);
        }
        let ask = |from: u64| dispositions(task, from, from + LARGE_PAGE);
        let (written, untouched) = (ask(own), ask(own + LARGE_PAGE));
        mach_vm_deallocate(task, own, size);
        let all = |found: Option<(u64, u64, Vec<i32>)>, place: PagePlace| {
            found.is_some_and(|(_, _, answers)| answers.into_iter().all(|answer| place_of(answer) == place))
        };
        all(written, PagePlace::Held) && all(untouched, PagePlace::Untouched)
    })
}

/// How much memory `process` has, as macOS counts it.
pub fn memory_use(process: &Process) -> Result<MemoryUse> {
    let mut info = task_vm_info::default();
    // Up to and with the footprint, which every macOS the editor runs on gives.
    let mut count = (offset_of!(task_vm_info, min_address) / size_of::<natural_t>()) as u32;
    let code = unsafe { task_info(process.task(), TASK_VM_INFO, (&raw mut info).cast(), &mut count) };
    if code != KERN_SUCCESS {
        return Err(Error::Mach { op: "task_info", code });
    }
    Ok(MemoryUse { resident: info.resident_size, own: info.phys_footprint, compressed: Some(info.compressed) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the kernel's source says of the call, on pages of the test's own. It does not show how a compressed page is
    /// told: macOS compresses none on request.
    #[test]
    fn macos_tells_untouched_pages_and_asking_leaves_them_so() {
        let process = Process::open_read_write(std::process::id()).expect("open this process");
        assert!(tells_untouched(), "this macOS tells untouched pages");
        let at = process.allocate(8 * LARGE_PAGE as usize).expect("memory of its own");
        let page = |page: u64| at + page * LARGE_PAGE;
        process.write_bytes(page(2), &[7]).expect("write a page");
        process.write_bytes(page(5), &[7]).expect("write a page");
        let parts = || {
            let (from, size, answers) = dispositions(process.task(), page(0), page(8)).expect("macOS answers");
            let parts = parts_with_data(&answers, size, from, page(0)..page(8));
            // Whichever size the pages are, by the larger of the two.
            parts.into_iter().map(|part| (part.start - at) / LARGE_PAGE).collect::<Vec<_>>()
        };
        assert_eq!(parts(), [2, 5]);
        assert_eq!(parts(), [2, 5], "asking has touched none");
    }

    #[test]
    fn every_page_is_read_unless_asked_otherwise() {
        let process = Process::open_read_write(std::process::id()).expect("open this process");
        let at = process.allocate(4 * LARGE_PAGE as usize).expect("memory of its own");
        if !leaves_untouched() {
            assert_eq!(touched(&process, at, at + 4 * LARGE_PAGE), vec![at..at + 4 * LARGE_PAGE]);
        }
        assert!(touched(&process, at, at).is_empty());
    }

    #[test]
    fn a_process_has_memory() {
        let process = Process::open_read(std::process::id()).expect("open this process");
        let memory = memory_use(&process).expect("macOS says how much");
        assert!(memory.resident > 0 && memory.own > 0);
    }
}
