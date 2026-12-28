# Pages the game never touched

Where nothing the editor reads leads to an object, it goes over all the memory the game has taken (`rtti::scan_heap`).
Part of that memory the game took and never used. This is what the two systems do when the editor reads it, how they say
which pages those are, and how to measure both.

| | Windows | macOS |
|---|---|---|
| Reading such a page makes the game take memory | yes, measured (PR 456) | by the kernel's source, yes; **not measured** |
| Asked about with | `QueryWorkingSetEx` | `mach_vm_page_range_query` |
| Left out of the pass | yes | only with `FMLIBRE_LEAVE_UNTOUCHED=1` |

## macOS, from the kernel's source

The tests of this ran on one of GitHub's Macs (macOS 26.7.3, Apple silicon): there macOS told untouched pages of the
test's own from written ones, asking left them untouched, and they read as zeros. Not measured on any Mac: what reading
them adds, what macOS says of compressed pages, and the game itself. What follows is read from Apple's public source of
the kernel, [apple-oss-distributions/xnu](https://github.com/apple-oss-distributions/xnu), `main` in December 2026
(macOS 26). Apple has no other documentation of the call: `mach/mach_vm.h` declares it, and the manual page of
`mincore`, which asks the same function about the caller's own pages, does not mention compressed ones.

**Who reads.** The bridge hands the editor the game's task port and does nothing more. The editor's own process then
calls `mach_vm_read_overwrite` on that port, and the kernel takes the pages out of the game's memory on its behalf
(`osfmk/vm/vm_user.c`). How depends on the size (`vm_map_copyin_internal` in `osfmk/vm/vm_map.c`):

- Up to 32 KB on Apple silicon, 16 KB on Intel (`msg_ool_size_small`, `KHEAP_MAX_SIZE`): the kernel copies through a
  buffer, with the game's memory switched in (`copyinmap`). A page nobody touched is filled with zeros and mapped in the
  game, as if the game had read it. The game's resident size and footprint should grow.
- Larger, as the pass reads (1 MB): the kernel shares the memory and copies from there (`vm_fault_copy`). Where the game
  has touched nothing of a region, there is no object behind it, and nothing is taken. Where it has touched some of it,
  the missing page is made in the game's object, but not mapped in the game. **The Mac loses the memory, while the
  game's footprint in Activity Monitor may not show it.** So the probe counts untouched pages, not only the footprint.

**Who is asked.** `mach_vm_page_range_query` gives a word of bits for each page (`vm_map_page_range_info_internal`). It
looks the page up in the object's list of pages in memory (`PRESENT`), then in the slots of the compressor's pager
(`PAGED_OUT`), then the same in the objects it shadows; memory that a file backs has `EXTERNAL`. It touches nothing. It
gives 0 only where there is no such page anywhere.

**Compressed and swapped pages.** A page goes through the compressor before it goes to disk, and keeps its slot in the
pager until it is back in memory, so both read as `PAGED_OUT`. A page that is being compressed stays in the object's
list until its slot is filled (`vm_pageout_compress_page`). The kernel decides the same way itself, when the game
touches a page, whether to ask the compressor or to give a page of zeros (`MUST_ASK_PAGER` in `osfmk/vm/vm_fault.c`).

**Versions.** The function does the same in the releases of macOS 11 to 15 looked at (xnu 7195.141.2, 8019.80.24,
8792.81.2, 10002.81.5, 11215.81.4) and in 26 (12377.41.6 and `main`). When the pages of the game and of the editor are
of different sizes, as with an Intel build of one of them under Rosetta, the call fails, and everything is read.

### Why it is off

On Windows the editor first tries its question on two pages of its own, one of them put out of memory. macOS has no such
request: `madvise(MADV_PAGEOUT)` is only for Apple's own test kernels and returns `ENOTSUP` elsewhere
(`bsd/kern/kern_mman.c`). So the check the editor can make at start covers a page in memory and an untouched one, but
not a compressed one. For that there is only the source, and a wrong answer would have the editor miss data. It stays
off until the probe has shown it on a Mac.

A page is left out only when its word is 0. Any bit, also one a later macOS may add, has it read. When the call is
missing, fails, or answers for pages of a size no Mac has, everything is read.

### Measuring it on a Mac

Build the probe from the branch (`cargo build --release -p fmlibre-probe`), with the bridge set up as in
[DEVELOPING](../DEVELOPING.md#on-macos). Note the Mac's model and memory, the macOS version and the game's build.

1. Without the game: `target/release/fmlibre-probe memory --own`. For each block, "asked" should add nothing. What
   "read" does to "never touched", the resident size and the footprint is the answer to the first question of issue 464.
2. Save your work and close other apps, then run `target/release/fmlibre-probe memory --own --fill 16000`, with the
   Mac's memory in MB as the number. It fills memory until macOS compresses some pages it knows, and stops there. The
   Mac may be slow for a minute. It must end with "No page with data was taken for one never touched", and more than 0
   MB compressed. If none was compressed, use a larger number.
3. Start the game from Steam, load a save, wait until it has settled, and leave it alone. Then, as the editor is now:

   ```sh
   target/release/fmlibre-probe memory --pass
   target/release/fmlibre-probe save-file > all.txt
   target/release/fmlibre-probe prizes >> all.txt
   target/release/fmlibre-probe rules >> all.txt
   target/release/fmlibre-probe substitutes >> all.txt
   target/release/fmlibre-probe matches >> all.txt
   ```

4. Quit the game, start it again and load the same save, so that it has its untouched pages back. Then with them left
   out:

   ```sh
   export FMLIBRE_LEAVE_UNTOUCHED=1
   target/release/fmlibre-probe memory --pass
   target/release/fmlibre-probe save-file > left-out.txt
   target/release/fmlibre-probe prizes >> left-out.txt
   target/release/fmlibre-probe rules >> left-out.txt
   target/release/fmlibre-probe substitutes >> left-out.txt
   target/release/fmlibre-probe matches >> left-out.txt
   target/release/fmlibre-probe memory --check
   diff all.txt left-out.txt
   ```

   "Never touched" should stay as it was after the pass, `--check` should end with "All of it was zeros", and `diff`
   should show only times and addresses. In the first lines of `memory`, compare "compressed", which macOS counts for
   the whole game, with "compressed or moved out", which the call says of the game's data: the second near 0 while the
   first is large would mean that the call misses compressed pages.
5. The app: quit the game, load the save again, and note `memory` before the app is open, once it has connected, and
   after **Reload data**. Do it once with the app started as usual, and once started from Terminal with the variable
   set: `FMLIBRE_LEAVE_UNTOUCHED=1 FMLibreEditor.app/Contents/MacOS/FMLibreEditor`.

It can be turned on for everybody (`leaves_untouched` in `crates/fmlibre-mem/src/macos/touched.rs`) once step 2 has
shown compressed pages told apart, step 4 finds the same and only zeros, and step 1 or 4 shows that there is memory to
save.

## Windows, on Steam or with 8 GB

PR 456 was measured on Game Pass, on a computer with more memory. Version 0.6.2 is the last without it.

The short check needs only the probe (`cargo build --release -p fmlibre-probe`, or an `fmlibre-probe.exe` somebody
built):

1. Start the game, load a save, and leave it alone until its memory settles. Do not open the editor.
2. `target\release\fmlibre-probe.exe memory --pass --check`

   It prints three sets of numbers: before, after a pass as the editor makes it now, and after reading the untouched
   pages too, as 0.6.2 did. Note "working set" and "never touched" of each. The pass should leave "never touched" as it
   was (a few MB of change are the game's own doing), the last set shows what 0.6.2 added, and the last line should say
   that all of it was zeros.
3. Quit the game afterwards: until then it keeps what the last step made it take.

The full check, with the app as it is used:

| Note each time | How |
|---|---|
| Working set, never touched | `fmlibre-probe.exe memory` |
| Memory in use, and committed | Task Manager, Performance, Memory |
| Seconds a **Reload data** takes | a watch, from the click to the list being back |

1. **Before.** Start the game and load the save. Note the numbers. Open version 0.6.2, let it connect, and note them
   again. Click **Reload data**, time it, and note them again. Close the editor and quit the game.
2. **After.** The same from the start, same save, with a version later than 0.6.2, or the app built from `main` (`cd
   app; npm install; npm run release`).

With 8 GB, Windows moves the game's memory out while it runs, so the working set goes up and down by itself. "Never
touched" is the number to go by: with 0.6.2 it falls to near 0 once the editor connects, and later it should not. Say
which storefront and build the game is (`fmlibre-probe.exe diagnostics` prints both), how much memory the computer has,
and what else was open.
