use std::ffi::c_void;
use std::ops::Range;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree, VirtualUnlock,
};
use windows_sys::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, K32QueryWorkingSetEx, PROCESS_MEMORY_COUNTERS_EX, PSAPI_WORKING_SET_EX_INFORMATION,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use super::process::Process;
use crate::error::{Error, Result};
use crate::pages::{MemoryUse, PagePlace};

/// A page of memory, the least Windows gives a process at once.
const PAGE: u64 = 0x1000;

/// The most pages asked about at once.
const ASKED: u64 = 4096;

/// Where Windows says a page is that the process does not hold now, in bits 22 and 23 of what it answers: nowhere, or
/// else in memory or on disk.
const LOCATION: u32 = 22;
const NOWHERE: usize = 0;

/// The parts of `[start, end)`, private memory of `process`, that can hold anything but zeros: all of it but the pages
/// the process took and nobody has touched since. Windows only gives a process memory for such a page once it is
/// touched, and another process reading it counts: the first pass over all a game had taken made it hold a gigabyte
/// more than before. All of the range where Windows does not tell those pages from the ones it has moved out to disk.
pub fn touched(process: &Process, start: u64, end: u64) -> Vec<Range<u64>> {
    let mut parts: Vec<Range<u64>> = Vec::new();
    let mut add = |part: Range<u64>| match parts.last_mut() {
        Some(last) if last.end == part.start => last.end = part.end,
        _ => parts.push(part),
    };
    let mut at = start & !(PAGE - 1);
    while at < end {
        let count = (end - at).div_ceil(PAGE).min(ASKED);
        let next = at + count * PAGE;
        match tells_untouched().then(|| places(process.raw_handle(), at, count)).flatten() {
            Some(places) => {
                for (page, _) in (0..).zip(places).filter(|&(_, place)| place != Some(NOWHERE)) {
                    let from = at + page * PAGE;
                    add(from.max(start)..(from + PAGE).min(end));
                }
            }
            None => add(at.max(start)..next.min(end)),
        }
        at = next;
    }
    parts
}

/// The size of the pages of `process`, and where each of those `[start, end)` lies in is, without touching any. `None`
/// where Windows does not answer, or does not tell untouched pages.
pub fn page_places(process: &Process, start: u64, end: u64) -> Option<(u64, Vec<PagePlace>)> {
    let mut found = Vec::new();
    let mut at = start & !(PAGE - 1);
    while at < end {
        let count = (end - at).div_ceil(PAGE).min(ASKED);
        let places = tells_untouched().then(|| places(process.raw_handle(), at, count)).flatten()?;
        found.extend(places.into_iter().map(|place| match place {
            None => PagePlace::Held,
            Some(NOWHERE) => PagePlace::Untouched,
            Some(_) => PagePlace::Elsewhere,
        }));
        at += count * PAGE;
    }
    Some((PAGE, found))
}

/// How much memory `process` has, as Windows counts it.
pub fn memory_use(process: &Process) -> Result<MemoryUse> {
    let mut counters: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    counters.cb = size;
    if unsafe { K32GetProcessMemoryInfo(process.raw_handle(), (&raw mut counters).cast(), size) } == 0 {
        return Err(Error::last("GetProcessMemoryInfo"));
    }
    Ok(MemoryUse { resident: counters.WorkingSetSize as u64, own: counters.PrivateUsage as u64, compressed: None })
}

/// Where each of the `count` pages from `at` on is: none for one the process holds now. `None` where Windows does not
/// answer.
fn places(process: HANDLE, at: u64, count: u64) -> Option<Vec<Option<usize>>> {
    let mut pages: Vec<PSAPI_WORKING_SET_EX_INFORMATION> = (0..count)
        .map(|page| {
            let mut asked: PSAPI_WORKING_SET_EX_INFORMATION = unsafe { std::mem::zeroed() };
            asked.VirtualAddress = (at + page * PAGE) as *mut c_void;
            asked
        })
        .collect();
    let size = u32::try_from(size_of_val(pages.as_slice())).ok()?;
    if unsafe { K32QueryWorkingSetEx(process, pages.as_mut_ptr().cast(), size) } == 0 {
        return None;
    }
    let place = |page: &PSAPI_WORKING_SET_EX_INFORMATION| {
        let flags = unsafe { page.VirtualAttributes.Flags };
        (flags & 1 == 0).then_some((flags >> LOCATION) & 3)
    };
    Some(pages.iter().map(place).collect())
}

/// Whether this Windows says where a page is that a process does not hold. What Microsoft documents of the answer leaves
/// those bits out, so it is tried once, on two pages of the editor's own: one written and then put out of its working
/// set, which must not look like the other, never touched. Where it does, nothing is left out.
fn tells_untouched() -> bool {
    static TELLS: OnceLock<bool> = OnceLock::new();
    *TELLS.get_or_init(|| unsafe {
        let own = VirtualAlloc(std::ptr::null(), 2 * PAGE as usize, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        if own.is_null() {
            return false;
        }
        own.cast::<u64>().write_volatile(1);
        // Unlocking a page that is not locked puts it out of the working set.
        VirtualUnlock(own, PAGE as usize);
        let found = places(GetCurrentProcess(), own as u64, 2);
        VirtualFree(own, 0, MEM_RELEASE);
        matches!(found.as_deref(), Some([Some(moved), Some(NOWHERE)]) if *moved != NOWHERE)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Memory of the test's own, taken from Windows and given back to it.
    struct Taken(u64);

    impl Taken {
        fn new(pages: u64) -> Self {
            let size = (pages * PAGE) as usize;
            let at = unsafe { VirtualAlloc(std::ptr::null(), size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
            assert!(!at.is_null());
            Self(at as u64)
        }

        fn write(&self, page: u64) {
            unsafe { ((self.0 + page * PAGE) as *mut u64).write_volatile(7) };
        }
    }

    impl Drop for Taken {
        fn drop(&mut self) {
            unsafe { VirtualFree(self.0 as *mut c_void, 0, MEM_RELEASE) };
        }
    }

    #[test]
    fn pages_nobody_touched_are_left_out_and_stay_untouched() {
        let process = Process::open_read(std::process::id()).expect("open this process");
        assert!(tells_untouched(), "this Windows tells untouched pages");
        let taken = Taken::new(3 * ASKED);
        let at = |page: u64| taken.0 + page * PAGE;
        let all = || touched(&process, at(0), at(3 * ASKED));
        assert!(all().is_empty());
        // Beside each other, on either side of what is asked at once, and one that has been put out of memory.
        for page in [2, 3, ASKED - 1, ASKED, 2 * ASKED + 5] {
            taken.write(page);
        }
        unsafe { VirtualUnlock(at(2 * ASKED + 5) as *const c_void, PAGE as usize) };
        let parts = [at(2)..at(4), at(ASKED - 1)..at(ASKED + 1), at(2 * ASKED + 5)..at(2 * ASKED + 6)];
        assert_eq!(all(), parts);
        // Asking has touched none of the others, and a range within a page keeps to its ends.
        assert_eq!(all(), parts);
        let (size, places) = page_places(&process, at(0), at(3 * ASKED)).expect("Windows answers");
        assert_eq!((size, places.len() as u64), (PAGE, 3 * ASKED));
        assert_eq!(places[2..5], [PagePlace::Held, PagePlace::Held, PagePlace::Untouched]);
        assert_eq!(places[2 * ASKED as usize + 5], PagePlace::Elsewhere);
        assert_eq!(touched(&process, at(2) + 0x10, at(3) + 0x20), vec![at(2) + 0x10..at(3) + 0x20]);
        assert_eq!(touched(&process, at(1), at(2) + 8), vec![at(2)..at(2) + 8]);
    }
}
