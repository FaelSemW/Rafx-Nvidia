//! Replaces the command-context `clzero` loops with AVX2 cache-resident stores
//! (`RAFX_PATCH_CTX_CLEAR`, default on).
//!
//! Adapted from `lewisdoesstuff/qfv` (`crates/victory-loader/src/title_hooks/ctx_clear.rs`,
//! GPL-3.0-or-later).

use super::{Class, Draft, Hook, Refused};

pub static HOOK: Hook = Hook {
    name: "ctx-clear",
    switch: "RAFX_PATCH_CTX_CLEAR",
    class: Class::Parity,
    what: "command context clear: cache-resident AVX2 stores, no clzero",
    plan,
    live: None,
    report: None,
};

const AT: usize = 0x4E8_AA30;
const CODE: [u8; 38] = [
    0x48, 0x3D, 0x7F, 0xC6, 0xFF, 0xFF,
    0x0F, 0x87, 0xE9, 0x00, 0x00, 0x00,
    0x49, 0x81, 0xFA, 0x7F, 0xE4, 0xFF, 0xFF,
    0x0F, 0x87, 0xDC, 0x00, 0x00, 0x00,
    0x49, 0x81, 0xF9, 0x3F, 0xF3, 0xFF, 0xFF,
    0x0F, 0x87, 0xCF, 0x00, 0x00, 0x00,
];
const TAIL: usize = 0x4E8_AAFC;
const TAIL_CODE: [u8; 6] = [0xC5, 0xF8, 0x57, 0xC0, 0x48, 0xB8];
const CLEARED: std::ops::Range<usize> = 0x40..0x7440;

fn code() -> Vec<u8> {
    let mut c = vec![0xC5, 0xF8, 0x57, 0xC0]; // vxorps xmm0, xmm0, xmm0
    c.extend([0x48, 0x8D, 0x91]); // lea rdx, [rcx + CLEARED.end]
    c.extend((CLEARED.end as u32).to_le_bytes());
    let top = c.len();
    c.extend([0xC5, 0xFC, 0x29, 0x00]); // vmovaps [rax], ymm0
    c.extend([0xC5, 0xFC, 0x29, 0x40, 0x20]); // vmovaps [rax+20h], ymm0
    c.extend([0x48, 0x83, 0xC0, 0x40]); // add rax, 40h
    c.extend([0x48, 0x39, 0xD0]); // cmp rax, rdx
    let back = top as i64 - (c.len() as i64 + 2);
    c.extend([0x72, back as i8 as u8]); // jb top
    let tail = (TAIL as i64 - (AT + c.len() + 5) as i64) as i32;
    c.push(0xE9); // jmp tail
    c.extend(tail.to_le_bytes());
    c
}

fn plan(d: &mut Draft, _: &str) -> Result<String, Refused> {
    #[cfg(target_arch = "x86_64")]
    if !std::arch::is_x86_feature_detected!("avx") {
        return Err(Refused::NotNeeded("host CPU lacks AVX"));
    }
    d.relies_on("context clear's tail", TAIL, &TAIL_CODE)?;
    d.code("context clear", AT, &CODE, &code())?;
    Ok(format!("{} bytes a clear", CLEARED.len()))
}

#[cfg(test)]
mod tests {
    use super::super::insn;
    use super::*;

    #[test]
    fn the_loop_goes_back_to_its_first_store_and_out_to_the_tail() {
        let c = code();
        assert!(c.len() <= CODE.len() && insn::is_whole(&c));
        let (mut at, mut targets, mut starts) = (0, vec![], vec![]);
        while at < c.len() {
            let i = insn::decode(&c[at..]).unwrap();
            starts.push(AT + at);
            targets.extend(i.target(&c[at..], (AT + at) as u64));
            at += i.len;
        }
        assert_eq!(targets, [starts[2] as u64, TAIL as u64]);
        assert_eq!(CLEARED.len() % 0x40, 0);
    }
}
