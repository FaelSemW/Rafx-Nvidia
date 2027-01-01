//! Recovery from missing objects of the title: in its scripts, and in the entity search (Series 1.0.2.1).
//! On by default, as the alternative is a certain crash. `RAFX_SCRIPT_GUARD=0` turns all of it off.
//!
//! Adapted from Bedrock / LinkoArts / Tequila (`crates/larp-loader/src/script_guard.rs`, GPL-3.0-or-later).

mod fields;

use std::cell::Cell;
use std::fmt;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, EXCEPTION_RECORD, WriteProcessMemory};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use crate::script_report::{LOAD_RVA, TITLE_HASH, read, script, word};

const LOAD_START: usize = LOAD_RVA - 8;
const LOAD: [u8; 15] = [
    0x49, 0x8b, 0x4d, 0x00, 0x48, 0x8b, 0x51, 0xf8, 0x8b, 0x12, 0xe9, 0xab, 0x2d, 0x00, 0x00,
];
const BRANCH_RVA: usize = 0x3de7e32;
const BRANCH: [u8; 22] = [
    0x4c, 0x8d, 0x7c, 0x0e, 0x02, 0x48, 0x8d, 0x04, 0x0e, 0xc4, 0xc1, 0x7b, 0x10, 0x07, 0x48, 0x89,
    0xc6, 0xe9, 0x03, 0xa8, 0xff, 0xff,
];
const TABLE_RVA: usize = 0x6553900;

const RELEASE_PROGRAM: u32 = 0x6c65_3e50;
const RELEASE_BLOCKS: [[u8; 50]; 2] = [release_block(0x7b, 0xb1), release_block(0xe6, 0x4d)];
const HANDLE_AT: [usize; 2] = [0x2c, 0x30];
const LOAD_AT: usize = 11;

const fn release_block(local: u8, field: u8) -> [u8; 50] {
    [
        0x03, 0x8b, 0xd5, 0xa0, 0x87, local, 0x7d, 0x93, field, 0x6d, 0x7d, 0x81, 0xf7, 0xd2, 0xdd,
        0x0b, 0x81, 0xf7, 0xd2, 0xe2, 0x48, 0x7c, 0x94, 0xd7, 0x32, 0x58, 0xdc, 0x32, local, 0x7d,
        0x93, field, 0xdd, 0x0b, 0x9e, 0x12, 0xdc, 0x32, local, 0x7d, 0x93, field, 0x1f, 0xcd,
        0xa5, 0xd9, 0x5b, 0x22, 0xa4, 0xd0,
    ]
}

const SEARCH_RVA: usize = 0x4aad563;
const SEARCH: [u8; 9] = [0x49, 0x8b, 0x4e, 0x08, 0xe8, 0x14, 0x8d, 0x30, 0x00];
const NO_MATCH_RVA: usize = 0x4aad5e9;
const NO_MATCH: [u8; 21] = [
    0x31, 0xed, 0x89, 0xe8, 0x48, 0x83, 0xc4, 0x78, 0x5b, 0x5d, 0x5f, 0x5e, 0x41, 0x5c, 0x41, 0x5d,
    0x41, 0x5e, 0x41, 0x5f, 0xc3,
];

static GUARDED_BASE: AtomicUsize = AtomicUsize::new(0);

static COUNTS: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];
const KINDS: usize = 6;
const SEARCHES: usize = 2;
const READS: usize = 3;
const WRITES: usize = 4;
const GIVEN_UP: usize = 5;

static LAST: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static FRAME: OnceLock<fn() -> u64> = OnceLock::new();

/// Arms the recovery for the known image.
pub fn enable_script_guard(hash: &str, base: usize, frame: fn() -> u64) -> bool {
    let on = hash == TITLE_HASH && base != 0 && load_code(base) && search_code(base);
    let _ = FRAME.set(frame);
    GUARDED_BASE.store(if on { base } else { 0 }, Ordering::Relaxed);
    on
}

fn load_code(base: usize) -> bool {
    has(base, LOAD_START, LOAD) && has(base, BRANCH_RVA, BRANCH)
}

fn search_code(base: usize) -> bool {
    has(base, SEARCH_RVA, SEARCH) && has(base, NO_MATCH_RVA, NO_MATCH)
}

fn has<const N: usize>(base: usize, rva: usize, code: [u8; N]) -> bool {
    base.checked_add(rva).and_then(read) == Some(code)
}

pub(crate) struct Counts([u64; KINDS], [u64; 2]);

pub(crate) fn counts() -> Option<Counts> {
    (GUARDED_BASE.load(Ordering::Relaxed) != 0).then(now)
}

fn now() -> Counts {
    let load = |from: &AtomicU64| from.load(Ordering::Relaxed);
    Counts(COUNTS.each_ref().map(load), LAST.each_ref().map(load))
}

impl fmt::Display for Counts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [first, second, searches, reads, writes, given_up] = self.0;
        write!(
            f,
            "script guard: missing objects: {first} and {second} handles skipped, {reads} fields read as zero, \
             {writes} writes left out; {searches} entity searches without a model; repeats given up {given_up}"
        )?;
        let [script, place] = self.1;
        if place == 0 {
            return Ok(());
        }
        let [(script, at), (rva, address)] =
            [script, place].map(|both| (both >> 32, both & 0xffff_ffff));
        write!(
            f,
            "; last field {address:#x} at title+{rva:#x}, script {script:#010x}+{at:#x}"
        )
    }
}

/// What a normal thread should log, if there is something new. It speaks for
/// the parachute guard as well.
pub fn script_guard_notice() -> Option<String> {
    crate::parachute_guard::notice().or_else(notice)
}

fn notice() -> Option<String> {
    static SAID: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];
    let counts = now();
    let new = |(said, &n): (&AtomicU64, &u64)| {
        let said = said.load(Ordering::Relaxed);
        n > said && (said < 8 || n >= 2 * said)
    };
    if !SAID.iter().zip(&counts.0).any(new) {
        return None;
    }
    for (said, &n) in SAID.iter().zip(&counts.0) {
        said.store(n, Ordering::Relaxed);
    }
    Some(counts.to_string())
}

pub(crate) fn recover(fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    let base = GUARDED_BASE.load(Ordering::Relaxed);
    if base == 0 {
        return false;
    }
    let kind = recover_for(base, fault, ctx, Instant::now).or_else(|| field(base, fault, ctx));
    let Some(kind) = kind else { return false };
    COUNTS[kind].fetch_add(1, Ordering::Relaxed);
    kind != GIVEN_UP
}

fn field(base: usize, fault: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> Option<usize> {
    let rva = ctx.Rip.wrapping_sub(base as u64);
    let kind = match fields::answer(base, fault, ctx, FRAME.get().map_or(0, |frame| frame()))? {
        fields::Done::Read => READS,
        fields::Done::Written => WRITES,
        fields::Done::GivenUp => GIVEN_UP,
    };
    let (id, at) = script(ctx).unwrap_or_default();
    LAST[0].store(
        (u64::from(id) << 32) | (at as u64 & 0xffff_ffff),
        Ordering::Relaxed,
    );
    LAST[1].store(
        (rva << 32) | fault.ExceptionInformation[1] as u64,
        Ordering::Relaxed,
    );
    Some(kind)
}

fn recover_for(
    base: usize,
    fault: &EXCEPTION_RECORD,
    ctx: &mut CONTEXT,
    now: impl FnOnce() -> Instant,
) -> Option<usize> {
    if fault.ExceptionCode != EXCEPTION_ACCESS_VIOLATION
        || fault.ExceptionFlags != 0
        || fault.NumberParameters != 2
        || fault.ExceptionInformation[0] != 0
        || fault.ExceptionAddress as usize != ctx.Rip as usize
    {
        return None;
    }
    let address = fault.ExceptionInformation[1];
    let rva = (ctx.Rip as usize).wrapping_sub(base);
    if rva == LOAD_RVA {
        let (handle, top) = release(base, address, ctx)?;
        if !gets_on(ctx.Rsi as usize, now()) {
            return Some(GIVEN_UP);
        }
        if !write(ctx.R13 as usize, top) {
            return None;
        }
        ctx.Rcx = (RELEASE_BLOCKS[handle].len() - LOAD_AT) as u64;
        ctx.Rip = (base + BRANCH_RVA) as u64;
        Some(handle)
    } else if rva == SEARCH_RVA {
        let entity = search(base, address, ctx)?;
        if !gets_on(entity, now()) {
            return Some(GIVEN_UP);
        }
        ctx.Rip = (base + NO_MATCH_RVA) as u64;
        Some(SEARCHES)
    } else {
        None
    }
}

fn release(base: usize, address: usize, ctx: &CONTEXT) -> Option<(usize, usize)> {
    let handle = HANDLE_AT.iter().position(|&at| at == address)?;
    let thread = word((ctx.Rsp as usize).checked_add(0x58)?)?;
    let stack = thread.checked_add(0x90)?;
    let top = word(stack)?;
    let slot = top.checked_sub(8)?;
    let rsi = ctx.Rsi as usize;
    let block = rsi.checked_sub(LOAD_AT)?;
    let next = block.checked_add(RELEASE_BLOCKS[handle].len())?;
    let sound = load_code(base)
        && word((ctx.Rsp as usize).checked_add(0x70)?)? == stack
        && ctx.R13 as usize == stack
        && ctx.Rbp as usize == thread
        && ctx.R12 as usize == base + TABLE_RVA
        && read::<1>(thread.checked_add(0x10)?)? == [1]
        && ctx.Rcx as usize == top
        && ctx.Rdx as usize == address
        && word(slot)? == address
        && stack.is_multiple_of(8)
        && top.is_multiple_of(8)
        && script(ctx)?.0 == RELEASE_PROGRAM
        && read(block)? == RELEASE_BLOCKS[handle]
        && read::<10>(next).is_some();
    sound.then_some((handle, slot))
}

fn search(base: usize, address: usize, ctx: &CONTEXT) -> Option<usize> {
    let sound = address == 8
        && (ctx.R14, ctx.R15, ctx.Rbx, ctx.Rbp) == (0, 0x40, 0, 0)
        && search_code(base);
    sound.then(|| word((ctx.Rsp as usize).checked_add(0x60)?))?
}

fn write(address: usize, value: usize) -> bool {
    let mut copied = 0;
    // SAFETY: the OS checks the destination range; the source is a live word.
    let ok = unsafe {
        WriteProcessMemory(
            GetCurrentProcess(),
            address as *const _,
            (&raw const value).cast(),
            size_of::<usize>(),
            &mut copied,
        )
    };
    ok != 0 && copied == size_of::<usize>()
}

const MOST: u32 = 64;
const TIGHT: Duration = Duration::from_millis(100);

#[derive(Clone, Copy)]
struct Repeat(usize, Option<Instant>, u32);

thread_local! {
    static REPEATS: Cell<[Repeat; 8]> = const { Cell::new([Repeat(0, None, 0); 8]) };
}

fn gets_on(place: usize, now: Instant) -> bool {
    REPEATS
        .try_with(|repeats| {
            let mut all = repeats.get();
            let on = counted(&mut all, place, now);
            repeats.set(all);
            on
        })
        .unwrap_or(false)
}

fn counted(repeats: &mut [Repeat; 8], place: usize, now: Instant) -> bool {
    let recent = |r: &Repeat| r.1.is_some_and(|since| now.saturating_duration_since(since) < TIGHT);
    if let Some(repeat) = repeats.iter_mut().find(|r| r.0 == place && recent(r)) {
        repeat.2 += 1;
        return repeat.2 <= MOST;
    }
    if let Some(oldest) = repeats.iter_mut().min_by_key(|r| r.1) {
        *oldest = Repeat(place, Some(now), 1);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READONLY, PAGE_READWRITE, VirtualAlloc,
        VirtualFree, VirtualProtect,
    };

    fn image() -> Vec<u8> {
        let mut image = vec![0u8; NO_MATCH_RVA + 64];
        image[LOAD_START..][..LOAD.len()].copy_from_slice(&LOAD);
        image[BRANCH_RVA..][..BRANCH.len()].copy_from_slice(&BRANCH);
        image[SEARCH_RVA..][..SEARCH.len()].copy_from_slice(&SEARCH);
        image[NO_MATCH_RVA..][..NO_MATCH.len()].copy_from_slice(&NO_MATCH);
        image
    }

    fn fault(rip: usize, address: usize) -> (EXCEPTION_RECORD, CONTEXT) {
        // SAFETY: the Windows structs contain integral fields, pointers and byte arrays.
        let (mut fault, mut ctx): (EXCEPTION_RECORD, CONTEXT) = unsafe { std::mem::zeroed() };
        fault.ExceptionCode = EXCEPTION_ACCESS_VIOLATION;
        fault.ExceptionAddress = rip as *mut _;
        fault.NumberParameters = 2;
        fault.ExceptionInformation[1] = address;
        ctx.Rip = rip as u64;
        (fault, ctx)
    }

    fn searching(base: usize, frame: &[usize; 16]) -> (EXCEPTION_RECORD, CONTEXT) {
        let (record, mut ctx) = fault(base + SEARCH_RVA, 8);
        ctx.R15 = 0x40;
        ctx.Rsp = frame.as_ptr() as u64;
        (record, ctx)
    }

    struct Script {
        base: usize,
        page: *mut usize,
        code: Vec<u8>,
        program: Vec<usize>,
        frame: Vec<usize>,
        values: Vec<usize>,
    }

    impl Script {
        fn new(base: usize) -> Self {
            // SAFETY: a new page, freed in `drop`.
            let page = unsafe {
                VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE)
            }
            .cast::<usize>();
            assert!(!page.is_null());
            let mut it = Self {
                base,
                page,
                code: [&RELEASE_BLOCKS.concat()[..], &[0x03, 0x8b, 0, 0, 0, 0, 0, 0, 0, 0]].concat(),
                program: vec![0; 30],
                frame: vec![0; 16],
                values: vec![7; 4],
            };
            it.program[0x10 / 8] = RELEASE_PROGRAM as usize;
            it.program[0xe8 / 8] = it.code.as_ptr() as usize;
            it.frame[0x50 / 8] = it.program.as_ptr() as usize;
            it.frame[0x58 / 8] = page as usize;
            it.frame[0x70 / 8] = page as usize + 0x90;
            it.set(0x10, 1);
            it.set(0x90, it.values.as_ptr() as usize + 3 * 8);
            it
        }

        fn set(&mut self, at: usize, value: usize) {
            // SAFETY: inside the page, which is writable here.
            unsafe { self.page.add(at / 8).write_volatile(value) };
        }

        fn top(&self) -> usize {
            // SAFETY: inside the page, which stays readable.
            unsafe { self.page.add(0x90 / 8).read_volatile() }
        }

        fn at(&mut self, handle: usize) -> (EXCEPTION_RECORD, CONTEXT) {
            let address = HANDLE_AT[handle];
            self.values[2] = address;
            let (record, mut ctx) = fault(self.base + LOAD_RVA, address);
            ctx.Rsp = self.frame.as_ptr() as u64;
            ctx.Rbp = self.page as u64;
            ctx.R13 = self.page as u64 + 0x90;
            ctx.R12 = (self.base + TABLE_RVA) as u64;
            ctx.Rcx = self.values.as_ptr() as u64 + 3 * 8;
            ctx.Rdx = address as u64;
            ctx.Rsi = (self.code.as_ptr() as usize + handle * 50 + LOAD_AT) as u64;
            (record, ctx)
        }

        fn protect(&self, how: u32) {
            let mut before = 0;
            // SAFETY: the page is this struct's own.
            assert_ne!(
                unsafe { VirtualProtect(self.page.cast(), 0x1000, how, &mut before) },
                0
            );
        }

        fn refuses(&self, record: &EXCEPTION_RECORD, mut ctx: CONTEXT, what: &str) {
            let (rip, rcx, top) = (ctx.Rip, ctx.Rcx, self.top());
            assert_eq!(
                recover_for(self.base, record, &mut ctx, Instant::now),
                None,
                "{what}"
            );
            assert_eq!((ctx.Rip, ctx.Rcx, self.top()), (rip, rcx, top), "{what}");
        }
    }

    impl Drop for Script {
        fn drop(&mut self) {
            // SAFETY: allocated in `new`, not used after.
            unsafe { VirtualFree(self.page.cast(), 0, MEM_RELEASE) };
        }
    }

    #[test]
    fn both_handles_take_the_scripts_own_branch() {
        let image = image();
        let base = image.as_ptr() as usize;
        for handle in 0..2 {
            let mut script = Script::new(base);
            let (record, mut ctx) = script.at(handle);
            let (rsi, top) = (ctx.Rsi, script.top());
            assert_eq!(
                recover_for(base, &record, &mut ctx, Instant::now),
                Some(handle)
            );
            assert_eq!(ctx.Rip as usize, base + BRANCH_RVA);
            assert_eq!(
                (ctx.Rsi + ctx.Rcx) as usize,
                script.code.as_ptr() as usize + (handle + 1) * 50
            );
            assert_eq!(ctx.Rsi, rsi);
            assert_eq!(script.top(), top - 8);
        }
    }

    #[test]
    fn a_load_that_does_not_check_is_left_alone() {
        let mut image = image();
        let base = image.as_ptr() as usize;
        let registers: [(&str, fn(&mut CONTEXT)); 8] = [
            ("rcx", |c| c.Rcx += 8),
            ("rdx", |c| c.Rdx = 0),
            ("rbp", |c| c.Rbp += 8),
            ("rsi", |c| c.Rsi += 1),
            ("rsp", |c| c.Rsp += 8),
            ("r12", |c| c.R12 += 8),
            ("r13", |c| c.R13 += 8),
            ("no frame", |c| c.Rsp = 0),
        ];
        let mut script = Script::new(base);
        for (what, spoil) in registers {
            let (record, mut ctx) = script.at(0);
            spoil(&mut ctx);
            script.refuses(&record, ctx, what);
        }
        let (mut record, ctx) = script.at(0);
        record.ExceptionInformation[1] = 0x30;
        script.refuses(&record, ctx, "the other handle's field");
        record.ExceptionInformation[1] = 0x2c;
        record.ExceptionInformation[0] = 1;
        script.refuses(&record, ctx, "a write");

        let (record, ctx) = script.at(0);
        for at in 0..50 {
            script.code[at] ^= 1;
            script.refuses(&record, ctx, "another script block");
            script.code[at] ^= 1;
        }
        let mixed = release_block(0x7b, 0x4d);
        script.code[..50].copy_from_slice(&mixed);
        script.refuses(&record, ctx, "a mixed block");
        script.code[..50].copy_from_slice(&RELEASE_BLOCKS[0]);
        script.program[0x10 / 8] ^= 1;
        script.refuses(&record, ctx, "another script");
        script.program[0x10 / 8] ^= 1;
        script.set(0x10, 2);
        script.refuses(&record, ctx, "a thread that has returned");
        script.set(0x10, 1);
        script.values[2] = 0x30;
        script.refuses(&record, ctx, "another value on the stack");
        script.values[2] = 0x2c;

        for at in [LOAD_START, LOAD_RVA, BRANCH_RVA, BRANCH_RVA + BRANCH.len() - 1] {
            image[at] ^= 1;
            script.refuses(&record, ctx, "changed code");
            image[at] ^= 1;
        }
        script.protect(PAGE_READONLY);
        script.refuses(&record, ctx, "a stack top that cannot be written");
        script.protect(PAGE_READWRITE);
        let mut ctx = ctx;
        assert_eq!(recover_for(base, &record, &mut ctx, Instant::now), Some(0));
    }

    #[test]
    fn a_tight_loop_is_given_up_and_a_retry_each_frame_is_not() {
        let image = image();
        let base = image.as_ptr() as usize;
        let mut script = Script::new(base);
        let full = script.top();
        let start = Instant::now();
        let mut run = |handle: usize, at: Duration| {
            script.set(0x90, full);
            let (record, mut ctx) = script.at(handle);
            recover_for(base, &record, &mut ctx, || start + at) == Some(handle)
        };
        for frame in 0..1000 {
            let at = Duration::from_millis(frame * 4);
            assert!(run(0, at) && run(1, at), "{frame}");
        }
        let later = Duration::from_secs(10);
        assert!((0..MOST).all(|_| run(0, later)));
        assert!(!run(0, later));
        assert!(run(1, later));
        assert!(run(0, later + TIGHT));
    }

    #[test]
    fn a_search_without_a_model_leaves_by_the_no_match_exit() {
        let mut image = image();
        let base = image.as_ptr() as usize;
        let mut frame = [0usize; 16];
        frame[0x60 / 8] = 0x1234;
        let run = |spoil: fn(&mut EXCEPTION_RECORD, &mut CONTEXT)| {
            let (mut record, mut ctx) = searching(base, &frame);
            spoil(&mut record, &mut ctx);
            let before = ctx.Rip;
            let answered = recover_for(base, &record, &mut ctx, Instant::now);
            assert_eq!(ctx.Rip != before, answered.is_some());
            answered.map(|kind| (kind, ctx.Rip as usize - base))
        };
        assert_eq!(run(|_, _| ()), Some((SEARCHES, NO_MATCH_RVA)));
        assert_eq!(run(|_, c| c.R14 = 0x10), None);
        assert_eq!(run(|_, c| c.R15 = 0), None);
        assert_eq!(run(|_, c| c.Rbx = 1), None);
        assert_eq!(run(|_, c| c.Rsp = 0), None);
        assert_eq!(run(|r, _| r.ExceptionInformation[1] = 0x10), None);
        assert_eq!(run(|r, _| r.ExceptionInformation[0] = 1), None);
        for at in [SEARCH_RVA, NO_MATCH_RVA, NO_MATCH_RVA + NO_MATCH.len() - 1] {
            image[at] ^= 1;
            assert_eq!(run(|_, _| ()), None, "{at:#x}");
            image[at] ^= 1;
        }
    }

    #[test]
    fn arms_only_for_the_known_code_and_counts_for_a_normal_thread() {
        let mut image = image();
        let base = image.as_ptr() as usize;
        let frame = [0usize; 16];
        let (record, ctx) = searching(base, &frame);
        assert!(!enable_script_guard("other image", base, || 0));
        assert!(!enable_script_guard(TITLE_HASH, 0, || 0));
        image[BRANCH_RVA] ^= 1;
        assert!(!enable_script_guard(TITLE_HASH, base, || 0));
        image[BRANCH_RVA] ^= 1;
        assert!(!recover(&record, &mut { ctx }));
        assert!(counts().is_none());

        assert!(enable_script_guard(TITLE_HASH, base, || 0));
        assert!(recover(&record, &mut { ctx }));
        assert_eq!(counts().unwrap().0[SEARCHES], 1);
        let said = notice().unwrap();
        assert!(said.contains("1 entity searches") && !said.contains("last field"), "{said}");
        COUNTS[SEARCHES].store(8, Ordering::Relaxed);
        assert!(notice().is_some());
        COUNTS[SEARCHES].store(15, Ordering::Relaxed);
        assert!(notice().is_none());
        COUNTS[SEARCHES].store(16, Ordering::Relaxed);
        assert!(notice().is_some());

        const BYTE_RVA: usize = 0x3de8e27;
        image[BYTE_RVA..][..5].copy_from_slice(&[0x0f, 0xb6, 0x4c, 0x11, 0x08]);
        let script = Script::new(base);
        let (missing, mut at_field) = fault(base + BYTE_RVA, 0x11d);
        at_field.Rdx = 0x115;
        at_field.Rsp = script.frame.as_ptr() as u64;
        at_field.Rsi = script.code.as_ptr() as u64 + 0x21;
        assert!(recover(&missing, &mut at_field));
        assert_eq!((at_field.Rcx, at_field.Rip as usize), (0, base + BYTE_RVA + 5));
        let said = notice().unwrap();
        assert!(said.contains("1 fields read as zero, 0 writes left out"), "{said}");
        assert!(
            said.ends_with("last field 0x11d at title+0x3de8e27, script 0x6c653e50+0x21"),
            "{said}"
        );
        at_field.Rip = (base + BYTE_RVA) as u64;
        at_field.Rcx = script.page as u64;
        assert!(!recover(&missing, &mut at_field));
        let most = Counts([999_999; KINDS], [u64::MAX, (0x3de_ffff << 32) | 0xffff]).to_string();
        assert!(most.len() <= 254, "{}: {most}", most.len());

        assert!(!enable_script_guard("other image", base, || 0));
        assert!(!recover(&record, &mut { ctx }));
        assert!(!recover(&missing, &mut { at_field }));
    }
}
