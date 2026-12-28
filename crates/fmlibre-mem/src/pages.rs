//! What the system says of the pages of a process's memory, and of all the memory it has.

#[cfg(any(target_os = "macos", test))]
use std::ops::Range;

/// Where a page of a process's own memory is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PagePlace {
    /// In memory.
    Held,
    /// Not in memory as it is: compressed, on disk, or elsewhere the system says. It can hold data all the same.
    Elsewhere,
    /// Nowhere: the process took it, and nobody has touched it since. It reads as zeros.
    Untouched,
}

/// How much memory a process has, in bytes.
#[derive(Debug, Clone, Copy)]
pub struct MemoryUse {
    /// What it has in memory now: the working set on Windows, the resident size on macOS.
    pub resident: u64,
    /// What it takes of the computer's memory, also what is moved out of it: the private bytes on Windows (untouched
    /// pages among them), the footprint on macOS, which Activity Monitor shows as Memory.
    pub own: u64,
    /// What of it macOS has compressed or put on disk. Windows does not say.
    pub compressed: Option<u64>,
}

/// The least macOS gives a process at once: 4 KB for Intel code, 16 KB for Apple silicon's.
#[cfg(any(target_os = "macos", test))]
const PAGE_SIZES: [u64; 2] = [0x1000, 0x4000];

/// Where a page is by what `mach_vm_page_range_query` answers for it (`VM_PAGE_QUERY_*`). The kernel sets a bit for a
/// page it finds in memory, one for a page its compressor has, on disk or not, and one for memory a file or a device
/// backs. Only a page with no bit at all is untouched: any other bit, also one a later macOS may add, makes it one that
/// can hold data.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn place_of(disposition: i32) -> PagePlace {
    const PRESENT: i32 = 0x1;
    match disposition {
        0 => PagePlace::Untouched,
        bits if bits & PRESENT != 0 => PagePlace::Held,
        _ => PagePlace::Elsewhere,
    }
}

/// The size of the pages the kernel answered for, `answers` of them for `len` bytes. `None` for a size no Mac has: then
/// it is not known which answer is for which page.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn page_size(len: u64, answers: u64) -> Option<u64> {
    PAGE_SIZES.into_iter().find(|size| answers.checked_mul(*size) == Some(len))
}

/// The parts of `range` that lie in pages that can hold data, those side by side as one. `answers` are for the pages of
/// `page` bytes from `from` on.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn parts_with_data(answers: &[i32], page: u64, from: u64, range: Range<u64>) -> Vec<Range<u64>> {
    let mut parts: Vec<Range<u64>> = Vec::new();
    for (at, &answer) in (from..).step_by(page as usize).zip(answers) {
        let part = at.max(range.start)..(at + page).min(range.end);
        if place_of(answer) == PagePlace::Untouched || part.is_empty() {
            continue;
        }
        match parts.last_mut() {
            Some(last) if last.end == part.start => last.end = part.end,
            _ => parts.push(part),
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers as the kernel's source gives them, by the names of its bits.
    const PRESENT: i32 = 0x1;
    const DIRTY: i32 = 0x8;
    const PAGED_OUT: i32 = 0x10;
    const COPIED: i32 = 0x20;
    const EXTERNAL: i32 = 0x80;

    #[test]
    fn only_a_page_macos_says_nothing_of_is_untouched() {
        assert_eq!(place_of(0), PagePlace::Untouched);
        assert_eq!(place_of(PRESENT | DIRTY), PagePlace::Held);
        // Compressed or on disk, a copy of such a page, one a file backs, and a bit no macOS has yet.
        for bits in [PAGED_OUT, PAGED_OUT | COPIED, COPIED, EXTERNAL, 1 << 20, i32::MIN] {
            assert_eq!(place_of(bits), PagePlace::Elsewhere, "{bits:#x}");
        }
    }

    #[test]
    fn the_pages_size_is_told_by_the_number_of_answers() {
        assert_eq!(page_size(0x10000, 4), Some(0x4000));
        assert_eq!(page_size(0x10000, 16), Some(0x1000));
        for answers in [0, 1, 3, 8, 17, u64::MAX] {
            assert_eq!(page_size(0x10000, answers), None, "{answers}");
        }
    }

    #[test]
    fn only_untouched_pages_are_left_out() {
        const PAGE: u64 = 0x4000;
        let at = |page: u64| 0x1_0000_0000 + page * PAGE;
        let answers = [0, PRESENT, PAGED_OUT, 0, 0, EXTERNAL, 0, PRESENT];
        let parts = |range| parts_with_data(&answers, PAGE, at(0), range);
        assert_eq!(parts(at(0)..at(8)), [at(1)..at(3), at(5)..at(6), at(7)..at(8)]);
        // A range that begins and ends within pages keeps to its ends; one among untouched pages has no parts.
        assert_eq!(parts(at(1) + 8..at(2) + 16), vec![at(1) + 8..at(2) + 16]);
        assert_eq!(parts(at(0) + 8..at(7) + 8), [at(1)..at(3), at(5)..at(6), at(7)..at(7) + 8]);
        assert!(parts(at(3)..at(5)).is_empty());
    }
}
