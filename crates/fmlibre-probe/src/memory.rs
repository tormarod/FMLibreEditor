//! `memory`: how much memory the game has, how many of its pages it never touched, and what the editor's reading adds.
//! With `--own` the same on pages of the probe's own, without the game. Never writes to the game.

#[cfg(target_os = "macos")]
use std::collections::BTreeMap;
use std::ops::Range;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use fmlibre_core::GAME_PLUGIN;
use fmlibre_mem::{MemoryUse, PagePlace, Process, list_modules, memory_use, page_places, regions};

const MB: u64 = 1 << 20;

/// The bytes read at a time, as the editor's pass over all of the memory reads them.
const LARGE_READ: u64 = MB;

/// Less than macOS copies through a buffer of its own (32 KB, 16 KB on an Intel Mac), as most of the editor's reads are:
/// a larger read shares the pages instead, which can end otherwise for one nobody has touched.
const SMALL_READ: u64 = 0x2000;

/// The bytes of each block `--own` tries.
const BLOCK: u64 = 32 * MB;

/// The larger of the sizes a page has.
const PAGE: u64 = 0x4000;

/// Bytes of a process's own data by where their pages are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Pages {
    held: u64,
    elsewhere: u64,
    untouched: u64,
}

impl Pages {
    fn add(&mut self, page: u64, places: &[PagePlace]) {
        for place in places {
            *match place {
                PagePlace::Held => &mut self.held,
                PagePlace::Elsewhere => &mut self.elsewhere,
                PagePlace::Untouched => &mut self.untouched,
            } += page;
        }
    }

    fn of(process: &Process, start: u64, end: u64) -> Option<Self> {
        let (page, places) = page_places(process, start, end)?;
        let mut pages = Self::default();
        pages.add(page, &places);
        Some(pages)
    }

    fn line(&self) -> String {
        format!(
            "{} in memory, {} compressed or moved out, {} never touched",
            megabytes(self.held),
            megabytes(self.elsewhere),
            megabytes(self.untouched)
        )
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / MB as f64)
}

/// What came to a number of bytes, with its sign.
fn change(before: u64, after: u64) -> String {
    format!("{:+.1} MB", (after as f64 - before as f64) / MB as f64)
}

#[cfg(windows)]
const NAMES: (&str, &str) = ("working set", "private bytes");
#[cfg(target_os = "macos")]
const NAMES: (&str, &str) = ("resident", "footprint");

/// What a process has at one moment.
struct Moment {
    memory: MemoryUse,
    pages: Option<Pages>,
}

impl Moment {
    /// All of the process's own data, as the editor's pass goes over it (its threads' stacks included here).
    fn of(process: &Process) -> Result<Self> {
        let mut pages = Some(Pages::default());
        for (start, end) in data(process) {
            pages = pages.zip(Pages::of(process, start, end)).map(|(all, more)| Pages {
                held: all.held + more.held,
                elsewhere: all.elsewhere + more.elsewhere,
                untouched: all.untouched + more.untouched,
            });
        }
        Ok(Self { memory: memory_use(process)?, pages })
    }

    fn print(&self, what: &str, before: Option<&Self>) {
        let of = |bytes: u64, was: Option<u64>| match was {
            Some(was) => format!("{} ({})", megabytes(bytes), change(was, bytes)),
            None => megabytes(bytes),
        };
        let was = before.map(|before| &before.memory);
        println!("{what}");
        println!("  {:<14} {}", NAMES.0, of(self.memory.resident, was.map(|was| was.resident)));
        println!("  {:<14} {}", NAMES.1, of(self.memory.own, was.map(|was| was.own)));
        if let Some(compressed) = self.memory.compressed {
            println!("  {:<14} {}", "compressed", of(compressed, was.and_then(|was| was.compressed)));
        }
        match &self.pages {
            Some(pages) => println!("  its data       {}", pages.line()),
            None => println!("  its data       the system does not say which pages it never touched"),
        }
        if let Some((was, now)) = before.and_then(|before| before.pages).zip(self.pages) {
            println!("  never touched  {}", change(was.untouched, now.untouched));
        }
    }
}

/// Where the data a process took for itself is.
fn data(process: &Process) -> Vec<(u64, u64)> {
    let regions = regions(process, 0x1_0000, 0x7FFF_FFFF_0000);
    regions.into_iter().filter(|region| region.holds_data()).map(|region| (region.base, region.end())).collect()
}

/// The game's memory; with `pass`, also after a pass over all of it as the editor makes when it connects; with `check`,
/// after reading every page the system says the game never touched too, each of which has to be all zeros.
pub fn game(process: &Process, pass: bool, check: bool) -> Result<()> {
    let mut last = Moment::of(process)?;
    last.print(&format!("The game (process {}) now", process.pid()), None);
    #[cfg(target_os = "macos")]
    println!(
        "  {} is {}",
        fmlibre_mem::LEAVE_UNTOUCHED,
        match std::env::var(fmlibre_mem::LEAVE_UNTOUCHED) {
            Ok(value) => format!("\"{value}\""),
            Err(_) => "not set: a pass reads every page".to_owned(),
        }
    );
    if pass {
        let modules = list_modules(process).context("listing modules")?;
        let plugin = modules.iter().find(|module| module.name == GAME_PLUGIN);
        let plugin = plugin.with_context(|| format!("{GAME_PLUGIN} is not loaded"))?;
        let started = Instant::now();
        // The editor's own pass, looking for something the game does not have: a vtable at an odd address.
        fmlibre_core::rtti::objects(process, plugin, &[plugin.base + 1])?;
        let took = started.elapsed();
        let now = Moment::of(process)?;
        now.print(&format!("After a pass over all of it ({took:.2?})"), Some(&last));
        last = now;
    }
    if check {
        let found = read_untouched(process, &data(process))?;
        Moment::of(process)?.print("After reading the pages it never touched too", Some(&last));
        found.print()?;
    }
    Ok(())
}

/// What reading the pages said to be untouched found.
#[derive(Default)]
struct Checked {
    read: u64,
    unreadable: u64,
    /// Where pages began that held something all the same.
    wrong: Vec<u64>,
}

impl Checked {
    fn print(&self) -> Result<()> {
        println!(
            "Read {} said to be never touched, {} not readable.",
            megabytes(self.read),
            megabytes(self.unreadable)
        );
        if self.wrong.is_empty() {
            println!("All of it was zeros: leaving it out misses nothing.");
            return Ok(());
        }
        for at in self.wrong.iter().take(10) {
            println!("  {at:#x} holds data");
        }
        bail!(
            "{} pages said to be never touched hold data. If the game was running on (not at a standstill), run it \
             again: it may have begun to use them meanwhile",
            self.wrong.len()
        )
    }
}

/// Reads the pages of `ranges` the system says nobody touched, each right after asking, and looks for data in them.
fn read_untouched(process: &Process, ranges: &[(u64, u64)]) -> Result<Checked> {
    let mut checked = Checked::default();
    let mut bytes = Vec::new();
    for &(start, end) in ranges {
        for from in (start..end).step_by(LARGE_READ as usize) {
            let to = (from + LARGE_READ).min(end);
            let (page, places) =
                page_places(process, from, to).context("the system does not say which are untouched")?;
            let first = from & !(page - 1);
            for (at, place) in (first..).step_by(page as usize).zip(places) {
                if place != PagePlace::Untouched {
                    continue;
                }
                bytes.resize(page as usize, 0);
                match process.read_into(at, &mut bytes) {
                    Ok(()) if bytes.iter().any(|&byte| byte != 0) => checked.wrong.push(at),
                    Ok(()) => {}
                    Err(_) => checked.unreadable += page,
                }
                checked.read += page;
            }
        }
    }
    Ok(checked)
}

/// Tries it on memory of the probe's own: what the system says of pages of each kind, and what reading them adds. With
/// `fill`, on the Mac, also what it says of pages it has compressed.
pub fn own(fill: Option<u64>) -> Result<()> {
    let process = Process::open_read_write(std::process::id())?;
    let mut buffer = vec![1u8; LARGE_READ as usize];
    // In this order: a system may take blocks side by side for one, and the first is of memory nothing was written to.
    let blocks = [
        ("never touched", false, LARGE_READ),
        ("never touched", false, SMALL_READ),
        ("one page in 64 written", true, LARGE_READ),
        ("one page in 64 written", true, SMALL_READ),
    ];
    println!("Blocks of {}, {} of the probe's own; what reading each adds:", megabytes(BLOCK), blocks.len());
    for (what, write, piece) in blocks {
        let at = process.allocate(BLOCK as usize)?;
        let range = at..at + BLOCK;
        if write {
            for page in range.clone().step_by(64 * PAGE as usize) {
                process.write_bytes(page, &[1])?;
            }
        }
        let ask = || Pages::of(&process, range.start, range.end);
        let before = (ask(), memory_use(&process)?);
        // Asked twice, so that what asking alone does would show.
        let asked = (ask(), memory_use(&process)?);
        for from in range.clone().step_by(piece as usize) {
            process.read_into(from, &mut buffer[..piece as usize])?;
        }
        let after = (ask(), memory_use(&process)?);
        println!("\n{what}, read {} KB at a time", piece >> 10);
        let said = |pages: Option<Pages>| pages.map_or("the system does not answer".to_owned(), |pages| pages.line());
        println!("  before  {}", said(before.0));
        println!(
            "  asked   {}; {} {}, {} {}",
            said(asked.0),
            NAMES.0,
            change(before.1.resident, asked.1.resident),
            NAMES.1,
            change(before.1.own, asked.1.own)
        );
        println!(
            "  read    {}; {} {}, {} {}",
            said(after.0),
            NAMES.0,
            change(asked.1.resident, after.1.resident),
            NAMES.1,
            change(asked.1.own, after.1.own)
        );
        print_answers(&process, &range);
    }
    match fill {
        Some(limit) => compressed(&process, limit * MB),
        None => Ok(()),
    }
}

/// What macOS answered for the pages of `range`, and for how many each.
#[cfg(target_os = "macos")]
fn print_answers(process: &Process, range: &Range<u64>) {
    let mut counts: BTreeMap<i32, usize> = BTreeMap::new();
    for answer in fmlibre_mem::page_answers(process, range.start, range.end).unwrap_or_default() {
        *counts.entry(answer).or_default() += 1;
    }
    let counts: Vec<_> = counts.iter().map(|(answer, pages)| format!("{answer:#x} for {pages}")).collect();
    println!("  answers {}", counts.join(", "));
}

#[cfg(windows)]
fn print_answers(_process: &Process, _range: &Range<u64>) {}

/// Fills memory with what does not compress, up to `limit` bytes, until the system has compressed pages of a block
/// written before, and looks at whether it still tells those from untouched ones.
fn compressed(process: &Process, limit: u64) -> Result<()> {
    const STEP: u64 = 64 * MB;
    let block = process.allocate(BLOCK as usize)?;
    let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
    let mut bytes = vec![0u8; LARGE_READ as usize];
    let pages = || (block..block + BLOCK).step_by(PAGE as usize);
    // Every other page, so that each kind lies beside the other.
    let written = |page: u64| ((page - block) / PAGE).is_multiple_of(2);
    for page in pages().filter(|&page| written(page)) {
        process.write_bytes(page, &page.to_le_bytes())?;
    }
    println!("\nEvery other page of a block written, then memory filled until some of them are compressed");
    let ask = || Pages::of(process, block, block + BLOCK).context("the system does not say which are untouched");
    let mut filled = 0;
    while filled < limit && ask()?.elsewhere == 0 {
        let at = process.allocate(STEP as usize)?;
        for from in (at..at + STEP).step_by(LARGE_READ as usize) {
            noise.fill(&mut bytes);
            process.write_bytes(from, &bytes)?;
        }
        filled += STEP;
    }
    let found = ask()?;
    println!("  after {}: {}", megabytes(filled), found.line());
    print_answers(process, &(block..block + BLOCK));
    let mut wrong = 0;
    for page in pages().filter(|&page| written(page)) {
        let (_, places) = page_places(process, page, page + PAGE).context("the system does not answer")?;
        // The number is at the start of the page, which is the first of its smaller ones.
        wrong += usize::from(places.first() == Some(&PagePlace::Untouched));
    }
    if wrong > 0 {
        bail!("{wrong} pages with data are said to be never touched: they must not be left out on this system");
    }
    for page in pages().filter(|&page| written(page)) {
        if process.read_u64(page)? != page {
            bail!("the page at {page:#x} does not hold what was written");
        }
    }
    if found.elsewhere == 0 {
        println!("  None was compressed: this shows nothing about compressed pages. Try a larger --fill.");
    } else {
        println!(
            "  No page with data was taken for one never touched, {} of them compressed.",
            megabytes(found.elsewhere)
        );
    }
    Ok(())
}

/// Bytes with no pattern to compress (xorshift).
struct Noise(u64);

impl Noise {
    fn fill(&mut self, bytes: &mut [u8]) {
        for word in bytes.as_chunks_mut::<8>().0 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            *word = self.0.to_le_bytes();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page that holds data is found among those read, wherever the system puts it: the check the probe makes of the
    /// game's pages does find what it looks for.
    #[test]
    fn reading_untouched_pages_finds_only_zeros() {
        let process = Process::open_read_write(std::process::id()).expect("open this process");
        let at = process.allocate(8 * PAGE as usize).expect("memory of its own");
        process.write_bytes(at + 3 * PAGE, &[1]).expect("write a page");
        let before = Pages::of(&process, at, at + 8 * PAGE).expect("the system answers");
        assert_eq!(before.held + before.untouched, 8 * PAGE);
        assert!((0x1000..=PAGE).contains(&before.held));
        let checked = read_untouched(&process, &[(at, at + 8 * PAGE)]).expect("the pages are read");
        assert_eq!((checked.read, checked.unreadable), (before.untouched, 0));
        assert!(checked.wrong.is_empty());
    }

    #[test]
    fn a_change_has_its_sign() {
        assert_eq!(change(10 * MB, 267 * MB), "+257.0 MB");
        assert_eq!(change(267 * MB, 10 * MB), "-257.0 MB");
        assert_eq!(change(MB, MB), "+0.0 MB");
    }
}
