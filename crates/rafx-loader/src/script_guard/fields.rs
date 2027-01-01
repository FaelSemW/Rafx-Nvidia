//! Fields of an object that is not there, which a script reads or writes (Series 1.0.2.1).
//!
//! Zero for a field of no object, and a write left out, adapted from Tequila / Bedrock
//! (`crates/larp-loader/src/script_guard/fields.rs`, GPL-3.0-or-later).

use std::cell::Cell;

use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, EXCEPTION_RECORD, M128A};

use crate::script_report::read;

/// Addresses under this are never mapped.
const NOTHING: usize = 0x1_0000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum In {
    Rax,
    Rcx,
    Rdx,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    Reads(In),
    Reads16,
    Writes,
    Counts,
}

struct Access(usize, &'static [u8], In, Does);

use Does::{Counts, Reads, Reads16, Writes};
use In::{Rax, Rcx, Rdx};

/// In the order of their addresses.
static ACCESSES: [Access; 82] = [
    Access(0x3de2693, &[0x88, 0x0c, 0x10], Rax, Writes),
    Access(0x3de2963, &[0x0f, 0xbe, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de298c, &[0x8b, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
    Access(0x3de29b9, &[0x66, 0x42, 0x89, 0x0c, 0x02], Rdx, Writes),
    Access(0x3de2b48, &[0x0f, 0xb6, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de2b63, &[0xc5, 0xf8, 0x29, 0x44, 0x08, 0x08], Rax, Writes),
    Access(0x3de2b7b, &[0x48, 0x8b, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
    Access(0x3de2c6e, &[0x42, 0x89, 0x0c, 0x02], Rdx, Writes),
    Access(0x3de2dd7, &[0x0f, 0xbf, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de2dfa, &[0xc5, 0xf8, 0x28, 0x44, 0x11, 0x08], Rcx, Reads16),
    Access(0x3de2f8e, &[0x4a, 0x89, 0x14, 0x01], Rcx, Writes),
    Access(0x3de312e, &[0x0f, 0xb7, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de3438, &[0x48, 0x89, 0x14, 0x08], Rax, Writes),
    Access(0x3de3548, &[0xc5, 0xf8, 0x29, 0x44, 0x08, 0x18], Rax, Writes),
    Access(0x3de3640, &[0x48, 0x89, 0x0a], Rdx, Writes),
    Access(0x3de3655, &[0x8b, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de374a, &[0xff, 0x44, 0x11, 0x08], Rcx, Counts),
    Access(0x3de37a5, &[0x48, 0x89, 0x14, 0x08], Rax, Writes),
    Access(0x3de39b5, &[0x0f, 0xb6, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de3d43, &[0x88, 0x0c, 0x10], Rax, Writes),
    Access(0x3de3e54, &[0x48, 0x89, 0x08], Rax, Writes),
    Access(0x3de4412, &[0x0f, 0xbe, 0x12], Rdx, Reads(Rdx)),
    Access(0x3de4587, &[0xc5, 0xf8, 0x10, 0x04, 0x11], Rcx, Reads16),
    Access(0x3de45c6, &[0x0f, 0xbf, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
    Access(0x3de45d8, &[0x0f, 0xb6, 0x12], Rdx, Reads(Rdx)),
    Access(0x3de460a, &[0x48, 0x8b, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de475c, &[0x0f, 0xbf, 0x12], Rdx, Reads(Rdx)),
    Access(0x3de477d, &[0x66, 0x42, 0x89, 0x0c, 0x02], Rdx, Writes),
    Access(0x3de4797, &[0x8b, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de498e, &[0x0f, 0xbe, 0x4c, 0x11, 0x18], Rcx, Reads(Rcx)),
    Access(0x3de49a5, &[0x0f, 0xb6, 0x4c, 0x11, 0x18], Rcx, Reads(Rcx)),
    Access(0x3de4ad5, &[0x0f, 0xbf, 0x4c, 0x11, 0x18], Rcx, Reads(Rcx)),
    Access(0x3de4ae7, &[0x0f, 0xb7, 0x12], Rdx, Reads(Rdx)),
    Access(0x3de4db1, &[0x88, 0x4c, 0x10, 0x08], Rax, Writes),
    Access(0x3de4eee, &[0xc5, 0xf8, 0x28, 0x44, 0x11, 0x18], Rcx, Reads16),
    Access(0x3de4f10, &[0x0f, 0xb7, 0x4c, 0x11, 0x18], Rcx, Reads(Rcx)),
    Access(0x3de4f6d, &[0x88, 0x4c, 0x10, 0x18], Rax, Writes),
    Access(0x3de4f8a, &[0xff, 0x04, 0x11], Rcx, Counts),
    Access(0x3de5030, &[0x8b, 0x12], Rdx, Reads(Rdx)),
    Access(0x3de508d, &[0x0f, 0xbf, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de527d, &[0x0f, 0xb6, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
    Access(0x3de52fb, &[0x66, 0x42, 0x89, 0x4c, 0x02, 0x18], Rdx, Writes),
    Access(0x3de531d, &[0x48, 0x8b, 0x44, 0x10, 0x08], Rax, Reads(Rax)),
    Access(0x3de5353, &[0x48, 0x89, 0x54, 0x08, 0x08], Rax, Writes),
    Access(0x3de53eb, &[0x8b, 0x4c, 0x11, 0x18], Rcx, Reads(Rcx)),
    Access(0x3de5401, &[0x48, 0x8b, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de551c, &[0x42, 0x89, 0x0c, 0x02], Rdx, Writes),
    Access(0x3de5542, &[0xff, 0x4c, 0x11, 0x08], Rcx, Counts),
    Access(0x3de5553, &[0x48, 0x8b, 0x12], Rdx, Reads(Rdx)),
    Access(0x3de558f, &[0x42, 0x89, 0x4c, 0x02, 0x18], Rdx, Writes),
    Access(0x3de56ea, &[0x4a, 0x89, 0x54, 0x01, 0x08], Rcx, Writes),
    Access(0x3de5770, &[0x48, 0x8b, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
    Access(0x3de591f, &[0x48, 0x8b, 0x4c, 0x11, 0x18], Rcx, Reads(Rcx)),
    Access(0x3de5e9e, &[0x4a, 0x89, 0x54, 0x01, 0x18], Rcx, Writes),
    Access(0x3de5f4f, &[0x42, 0x89, 0x4c, 0x02, 0x08], Rdx, Writes),
    Access(0x3de61cd, &[0x0f, 0xbe, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de62ca, &[0x8b, 0x44, 0x10, 0x08], Rax, Reads(Rax)),
    Access(0x3de64b2, &[0x0f, 0xbe, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
    Access(0x3de683b, &[0x8b, 0x04, 0x10], Rax, Reads(Rax)),
    Access(0x3de6878, &[0x88, 0x11], Rcx, Writes),
    Access(0x3de6899, &[0x48, 0x8b, 0x04, 0x10], Rax, Reads(Rax)),
    Access(0x3de68be, &[0x48, 0x89, 0x54, 0x08, 0x18], Rax, Writes),
    Access(0x3de6934, &[0x4a, 0x89, 0x14, 0x01], Rcx, Writes),
    Access(0x3de6968, &[0xc5, 0xf8, 0x11, 0x04, 0x08], Rax, Writes),
    Access(0x3de69c2, &[0x66, 0x42, 0x89, 0x4c, 0x02, 0x08], Rdx, Writes),
    Access(0x3de6d94, &[0x8b, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
    Access(0x3de6dc8, &[0x0f, 0xb7, 0x0c, 0x11], Rcx, Reads(Rcx)),
    Access(0x3de7067, &[0x66, 0x89, 0x11], Rcx, Writes),
    Access(0x3de72de, &[0x88, 0x4c, 0x10, 0x08], Rax, Writes),
    Access(0x3de73d0, &[0x66, 0x42, 0x89, 0x4c, 0x02, 0x08], Rdx, Writes),
    Access(0x3de792b, &[0x0f, 0xb7, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
    Access(0x3de7959, &[0xff, 0x0c, 0x11], Rcx, Counts),
    Access(0x3de7a01, &[0x89, 0x11], Rcx, Writes),
    Access(0x3de85b1, &[0x42, 0x89, 0x4c, 0x02, 0x08], Rdx, Writes),
    Access(0x3de8a50, &[0x0f, 0xbe, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
    Access(0x3de8a8d, &[0x4a, 0x89, 0x54, 0x01, 0x08], Rcx, Writes),
    Access(0x3de8e27, &[0x0f, 0xb6, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
    Access(0x3de8e42, &[0x48, 0x89, 0x54, 0x08, 0x08], Rax, Writes),
    Access(0x3de915c, &[0x8b, 0x52, 0x08], Rdx, Reads(Rdx)),
    Access(0x3de916c, &[0x8b, 0x52, 0x08], Rdx, Reads(Rdx)),
    Access(0x3de922e, &[0x0f, 0xbf, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
    Access(0x3de9724, &[0x0f, 0xb7, 0x4c, 0x11, 0x08], Rcx, Reads(Rcx)),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Done {
    Read,
    Written,
    GivenUp,
}

pub(super) fn answer(
    base: usize,
    fault: &EXCEPTION_RECORD,
    ctx: &mut CONTEXT,
    frame: u64,
) -> Option<Done> {
    let &Access(_, code, _, does) = access(base, fault, ctx)?;
    if !gets_on(frame) {
        return Some(Done::GivenUp);
    }
    let done = match does {
        Reads(to) => {
            *register(ctx, to) = 0;
            Done::Read
        }
        Reads16 => {
            // SAFETY: an exception's context carries the XMM registers.
            let xmm = unsafe { &mut ctx.Anonymous.FltSave.XmmRegisters };
            xmm[0] = M128A { Low: 0, High: 0 };
            Done::Read
        }
        Writes | Counts => Done::Written,
    };
    ctx.Rip += code.len() as u64;
    Some(done)
}

fn access(base: usize, fault: &EXCEPTION_RECORD, ctx: &CONTEXT) -> Option<&'static Access> {
    if fault.ExceptionCode != EXCEPTION_ACCESS_VIOLATION
        || fault.ExceptionFlags != 0
        || fault.NumberParameters != 2
        || fault.ExceptionAddress as usize != ctx.Rip as usize
    {
        return None;
    }
    let (kind, address) = (fault.ExceptionInformation[0], fault.ExceptionInformation[1]);
    let rva = (ctx.Rip as usize).checked_sub(base)?;
    let found = &ACCESSES[ACCESSES.binary_search_by_key(&rva, |access| access.0).ok()?];
    let &Access(_, code, object, does) = found;
    let expected = match does {
        Reads(_) | Reads16 => kind == 0,
        Writes => kind == 1,
        Counts => kind <= 1,
    };
    let mut copy = *ctx;
    let sound = expected
        && address < NOTHING
        && address >= *register(&mut copy, object) as usize
        && read::<8>(ctx.Rip as usize)?.starts_with(code);
    sound.then_some(found)
}

fn register(ctx: &mut CONTEXT, which: In) -> &mut u64 {
    match which {
        Rax => &mut ctx.Rax,
        Rcx => &mut ctx.Rcx,
        Rdx => &mut ctx.Rdx,
    }
}

const MOST: u32 = 100_000;

thread_local! {
    static SPENT: Cell<(u64, u32)> = const { Cell::new((0, 0)) };
}

fn gets_on(frame: u64) -> bool {
    SPENT
        .try_with(|spent| {
            let (last, before) = spent.get();
            let count = if last == frame { before.saturating_add(1) } else { 1 };
            spent.set((frame, count));
            count <= MOST
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FUNCTION: std::ops::Range<usize> = 0x3de2550..0x3de9bab;
    const THERE: u64 = 0x1_7000_0000;

    fn interpreter() -> (Vec<u8>, usize) {
        let mut code = vec![0x90u8; FUNCTION.len() + 8];
        for Access(rva, bytes, ..) in &ACCESSES {
            code[rva - FUNCTION.start..][..bytes.len()].copy_from_slice(bytes);
        }
        let base = code.as_ptr() as usize - FUNCTION.start;
        (code, base)
    }

    fn fault(
        base: usize,
        access: &Access,
        object: u64,
        address: usize,
    ) -> (EXCEPTION_RECORD, CONTEXT) {
        // SAFETY: the Windows structs contain integral fields, pointers and byte arrays.
        let (mut fault, mut ctx): (EXCEPTION_RECORD, CONTEXT) = unsafe { std::mem::zeroed() };
        fault.ExceptionCode = EXCEPTION_ACCESS_VIOLATION;
        fault.ExceptionAddress = (base + access.0) as *mut _;
        fault.NumberParameters = 2;
        fault.ExceptionInformation[0] = usize::from(access.3 == Writes);
        fault.ExceptionInformation[1] = address;
        ctx.Rip = (base + access.0) as u64;
        for which in [Rax, Rcx, Rdx] {
            *register(&mut ctx, which) = THERE;
        }
        *register(&mut ctx, access.2) = object;
        xmm0(&mut ctx).Low = 7;
        (fault, ctx)
    }

    fn xmm0(ctx: &mut CONTEXT) -> &mut M128A {
        // SAFETY: plain integers, all of them set by `fault`.
        unsafe { &mut ctx.Anonymous.FltSave.XmmRegisters[0] }
    }

    #[test]
    fn the_list_is_in_order_and_says_what_each_instruction_does() {
        assert!(ACCESSES.windows(2).all(|two| two[0].0 + two[0].1.len() <= two[1].0));
        assert!(ACCESSES.iter().all(|access| FUNCTION.contains(&access.0)));
        for Access(rva, code, object, does) in &ACCESSES {
            let mut rest = *code;
            if rest[0] == 0x66 {
                rest = &rest[1..];
            }
            if rest[0] & 0xf0 == 0x40 {
                assert_eq!(rest[0] & 0b101, 0, "{rva:#x}: another object register");
                rest = &rest[1..];
            }
            let opcode = match rest[0] {
                0x0f => 2,
                0xc5 => 3,
                _ => 1,
            };
            let (how, field) = (rest[opcode] >> 6, (rest[opcode] >> 3) & 7);
            let indexed = rest[opcode] & 7 == 4;
            let used = if indexed { rest[opcode + 1] & 7 } else { rest[opcode] & 7 };
            let named = |number: u8| [Rax, Rcx, Rdx][usize::from(number)];
            assert_eq!(named(used), *object, "{rva:#x}");
            let meant = match &rest[..opcode] {
                [0x0f, 0xb6 | 0xb7 | 0xbe | 0xbf] | [0x8b] => Reads(named(field)),
                [0xc5, 0xf8, 0x10 | 0x28] if field == 0 => Reads16,
                [0x88 | 0x89] | [0xc5, 0xf8, 0x11 | 0x29] => Writes,
                [0xff] if field < 2 => Counts,
                other => panic!("{rva:#x}: {other:02x?}"),
            };
            assert_eq!(meant, *does, "{rva:#x}");
            let behind = &rest[opcode + 1 + usize::from(indexed)..];
            assert!(
                how == 0 && behind.is_empty()
                    || how == 1 && matches!(behind, [0x08 | 0x18]),
                "{rva:#x}"
            );
        }
    }

    #[test]
    fn a_read_gives_zero_and_a_write_goes_nowhere() {
        let (_code, base) = interpreter();
        for access in &ACCESSES {
            for object in [0, 0x2c] {
                let (record, mut ctx) = fault(base, access, object, 0x11d);
                let reads = matches!(access.3, Reads(_) | Reads16);
                let done = answer(base, &record, &mut ctx, 1);
                assert_eq!(
                    done,
                    Some(if reads { Done::Read } else { Done::Written }),
                    "{:#x}",
                    access.0
                );
                assert_eq!(ctx.Rip as usize, base + access.0 + access.1.len());
                for which in [Rax, Rcx, Rdx] {
                    let now = match access.3 {
                        Reads(to) if to == which => 0,
                        _ if access.2 == which => object,
                        _ => THERE,
                    };
                    assert_eq!(*register(&mut ctx, which), now, "{:#x}", access.0);
                }
                assert_eq!(
                    xmm0(&mut ctx).Low,
                    if access.3 == Reads16 { 0 } else { 7 }
                );
            }
        }
    }

    #[test]
    fn any_other_fault_is_left_alone() {
        let (mut code, base) = interpreter();
        let refused = |what: &str, spoil: fn(&mut EXCEPTION_RECORD, &mut CONTEXT)| {
            for access in &ACCESSES {
                let (mut record, mut ctx) = fault(base, access, 0, 0x11d);
                spoil(&mut record, &mut ctx);
                let before = (ctx.Rip, ctx.Rax, ctx.Rcx, ctx.Rdx);
                assert_eq!(
                    answer(base, &record, &mut ctx, 1),
                    None,
                    "{what}: {:#x}",
                    access.0
                );
                assert_eq!(
                    (ctx.Rip, ctx.Rax, ctx.Rcx, ctx.Rdx),
                    before,
                    "{what}: {:#x}",
                    access.0
                );
            }
        };
        refused("an object that is there", |_, c| {
            for which in [Rax, Rcx, Rdx] {
                *register(c, which) = THERE;
            }
        });
        refused("an address that may be mapped", |r, _| {
            r.ExceptionInformation[1] = NOTHING
        });
        refused("a value across a wrong boundary", |r, _| {
            r.ExceptionInformation[1] = usize::MAX
        });
        refused("code that may not run", |r, _| r.ExceptionInformation[0] = 8);
        refused("another exception", |r, _| r.ExceptionCode = 0x4000_0015);
        refused("one the title may not go on from", |r, _| {
            r.ExceptionFlags = 1
        });
        refused("another thread's place", |r, _| {
            r.ExceptionAddress = std::ptr::null_mut()
        });
        refused("another instruction", |r, c| {
            c.Rip += 1;
            r.ExceptionAddress = c.Rip as *mut _;
        });
        for access in ACCESSES.iter().filter(|access| access.3 != Counts) {
            let (mut record, mut ctx) = fault(base, access, 0, 0x11d);
            record.ExceptionInformation[0] ^= 1;
            assert_eq!(
                answer(base, &record, &mut ctx, 1),
                None,
                "{:#x}",
                access.0
            );
        }
        for access in &ACCESSES {
            let (record, mut ctx) = fault(base, access, 0, 0x11d);
            for n in 0..access.1.len() {
                code[access.0 - FUNCTION.start + n] ^= 1;
                assert_eq!(
                    answer(base, &record, &mut ctx, 1),
                    None,
                    "{:#x}",
                    access.0
                );
                code[access.0 - FUNCTION.start + n] ^= 1;
            }
            assert!(answer(base, &record, &mut ctx, 1).is_some());
        }
    }

    #[test]
    fn a_script_that_stays_in_one_frame_is_given_up() {
        let (_code, base) = interpreter();
        assert!((0..MOST).all(|_| gets_on(5)));
        let (record, mut ctx) = fault(base, &ACCESSES[0], 0, 8);
        let before = ctx.Rip;
        assert_eq!(answer(base, &record, &mut ctx, 5), Some(Done::GivenUp));
        assert_eq!(ctx.Rip, before);
        assert_eq!(answer(base, &record, &mut ctx, 6), Some(Done::Written));
        assert!((1..MOST).all(|_| gets_on(6)));
        assert!(!gets_on(6));
    }
}
