//! A set of records that outgrows sixteen bits (`RAFX_GUARD_RECORDS`), from larp-more-better v0.8.1 via Bedrock.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use rafx_loader::DetourError;

const COMPACT: usize = 0x529_6600;
const KILL: usize = 0x4E4_E790;
const CALL: usize = 0x4DA_2EBC;
const CALL_IS: [u8; 5] = [0xE8, 0x3F, 0x37, 0x4F, 0x00];

const RELIES_ON: [(usize, &[u8]); 7] = [
    (
        0x4DA_2E3A,
        &[0x0F, 0xB7, 0x69, 0x26, 0x0F, 0xB7, 0x41, 0x28, 0x89, 0xEE, 0x01, 0xD6],
    ),
    (
        0x4DA_2EAC,
        &[0x49, 0x89, 0x5E, 0x08, 0x66, 0x41, 0x89, 0x7E, 0x28],
    ),
    (0x4DA_2EB7, &[0x48, 0x89, 0xCE, 0x89, 0xD7]),
    (
        0x4DA_2EC1,
        &[0x0F, 0xB7, 0x6E, 0x26, 0x0F, 0xB7, 0x46, 0x28],
    ),
    (0x4E4_E59E, &[0x80, 0xFB, PILES_UP, 0x74, 0xB8]),
    (
        KILL,
        &[
            0x56, 0x48, 0x83, 0xEC, 0x20, 0x0F, 0xB7, 0x41, 0x0C, 0xA9, 0x00, 0x10, 0x00, 0x00,
            0x75, 0x1A, 0x25, 0xFF, 0xEF, 0x00, 0x00, 0xC7, 0x41, 0x08, 0x00, 0x00, 0x00, 0x00,
            0xC6, 0x41, 0x0F, 0x00, 0x66, 0x89, 0x41, 0x0C,
        ],
    ),
    (
        COMPACT,
        &[
            0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83,
            0xEC, 0x18,
        ],
    ),
];

const MOST: u32 = 0xF000;
const KEPT: u32 = 0x8000;
const PILES_UP: u8 = 0x1A;

#[repr(C)]
struct Set {
    _head: usize,
    buffer: usize,
    _names: [usize; 2],
    _kinds: u32,
    records: u16,
    used: u16,
    room: u16,
    _flags: u16,
}

type Record = (usize, u8, u8);

static BASE: AtomicUsize = AtomicUsize::new(0);
static TRIMMED: AtomicU64 = AtomicU64::new(0);
static LEFT: AtomicU64 = AtomicU64::new(0);

unsafe fn walk(set: &Set) -> Option<Vec<Record>> {
    let end = set.buffer + usize::from(set.room);
    let mut at = end
        .checked_sub(usize::from(set.used))
        .filter(|&at| at >= set.buffer)?;
    let mut found = Vec::with_capacity(usize::from(set.records));
    for _ in 0..set.records {
        if at + 0x10 > end {
            return None;
        }
        // SAFETY: inside the buffer (checked).
        let (bytes, kind) = unsafe {
            (
                ((at + 0xE) as *const u8).read(),
                ((at + 0xF) as *const u8).read(),
            )
        };
        if bytes < 0x10 {
            return None;
        }
        found.push((at, bytes, kind));
        at += usize::from(bytes);
    }
    (at == end).then_some(found)
}

fn oldest(records: &[Record], kept: u32) -> Vec<usize> {
    let mut live: u32 = records
        .iter()
        .filter(|r| r.2 != 0)
        .map(|r| u32::from(r.1))
        .sum();
    let mut old = Vec::new();
    for &(at, bytes, kind) in records.iter().rev() {
        if live <= kept {
            break;
        }
        if kind == PILES_UP {
            old.push(at);
            live -= u32::from(bytes);
        }
    }
    old
}

unsafe extern "system" fn compact(set: *mut Set, more: u32) {
    let base = BASE.load(Ordering::Relaxed);
    // SAFETY: the title's function and its set.
    unsafe {
        std::mem::transmute::<usize, unsafe extern "system" fn(*mut Set)>(base + COMPACT)(set);
        if u32::from((*set).used) + more > MOST {
            trim(base, set, more);
        }
    }
}

#[cold]
unsafe fn trim(base: usize, set: *mut Set, more: u32) {
    // SAFETY: the title's functions and its set.
    let (before, dropped, after) = unsafe {
        let before = (*set).used;
        let kept = KEPT.min(MOST.saturating_sub(more));
        let old = walk(&*set)
            .map(|records| oldest(&records, kept))
            .unwrap_or_default();
        for &record in &old {
            std::mem::transmute::<usize, unsafe extern "system" fn(usize)>(base + KILL)(record);
        }
        if !old.is_empty() {
            std::mem::transmute::<usize, unsafe extern "system" fn(*mut Set)>(base + COMPACT)(set);
        }
        (before, old.len(), (*set).used)
    };
    if dropped == 0 {
        if let Some(count) = super::worth_a_line(&LEFT) {
            tracing::warn!(
                count,
                used = before,
                more,
                "title guard records: a set is nearly full and none of its records can go"
            );
        }
    } else if let Some(count) = super::worth_a_line(&TRIMMED) {
        tracing::warn!(
            count,
            dropped,
            before,
            after,
            "title guard records: the oldest records of a set about to pass 64 KiB were dropped"
        );
    }
}

/// # Safety
/// As [`super::install`], for the build the addresses are from.
pub(super) unsafe fn place(base: usize) -> Result<(), DetourError> {
    // SAFETY: compared first.
    unsafe {
        super::compare(base, &RELIES_ON)?;
        BASE.store(base, Ordering::Relaxed);
        rafx_loader::call_site(base + CALL, &CALL_IS, compact as *const () as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(records: &[(u8, u8)], spare: usize) -> (Vec<u8>, Set) {
        let used: usize = records.iter().map(|r| usize::from(r.0)).sum();
        let mut buffer = vec![0u8; used + spare];
        let mut at = spare;
        for &(bytes, kind) in records {
            (buffer[at + 0xE], buffer[at + 0xF]) = (bytes, kind);
            at += usize::from(bytes);
        }
        let set = Set {
            _head: 0,
            buffer: buffer.as_ptr() as usize,
            _names: [0; 2],
            _kinds: 0,
            records: records.len() as u16,
            used: used as u16,
            room: buffer.len() as u16,
            _flags: 0,
        };
        (buffer, set)
    }

    #[test]
    fn a_set_lies_as_the_title_reads_it() {
        assert_eq!(std::mem::offset_of!(Set, buffer), 0x8);
        assert_eq!(std::mem::offset_of!(Set, records), 0x24);
        assert_eq!(std::mem::offset_of!(Set, used), 0x26);
        assert_eq!(std::mem::offset_of!(Set, room), 0x28);
        let displacement = i32::from_le_bytes(CALL_IS[1..].try_into().unwrap());
        assert_eq!((CALL + 5).wrapping_add_signed(displacement as isize), COMPACT);
    }

    #[test]
    fn the_oldest_that_pile_up_go_until_half_is_left() {
        let mut kinds: Vec<(u8, u8)> = (0..1270).map(|_| (0x30, PILES_UP)).collect();
        kinds.extend([(0x20, 5), (0x20, 0), (0x40, 7)]);
        let (_buffer, set) = filled(&kinds, 0x80);
        // SAFETY: the buffer is alive.
        let records = unsafe { walk(&set) }.unwrap();
        assert_eq!(records.len(), 1273);
        let old = oldest(&records, KEPT);
        let live = 1270 * 0x30 + 0x60;
        let left = live - old.len() as u32 * 0x30;
        assert!(left <= KEPT && left + 0x30 > KEPT, "{left:#x}");
        assert_eq!(old[0], records[1269].0);
        assert!(old.windows(2).all(|pair| pair[1] == pair[0] - 0x30));
        assert!(oldest(&records, live).is_empty());
        assert!(oldest(&records[1270..], 0).is_empty());
    }

    #[test]
    fn a_set_that_does_not_add_up_is_left_alone() {
        let (mut buffer, set) = filled(&[(0x30, PILES_UP); 10], 0);
        // SAFETY: the buffer is alive.
        unsafe {
            assert!(walk(&set).is_some());
            assert!(walk(&Set { records: 11, ..set }).is_none());
            assert!(walk(&Set { records: 9, ..set }).is_none());
            assert!(walk(&Set { room: 0, ..set }).is_none());
        }
        buffer[0x30 + 0xE] = 8;
        // SAFETY: as above.
        assert!(unsafe { walk(&set) }.is_none());
    }
}
