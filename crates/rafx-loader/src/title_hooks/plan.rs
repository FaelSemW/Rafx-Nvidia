//! Byte-verified planning for load-time title hooks: each hook validates expected
//! instructions/data before generating edits or arena code, accepting/refusing cleanly.
//!
//! Adapted from `lewisdoesstuff/qfv` (`crates/victory-loader/src/title_hooks/plan.rs`,
//! GPL-3.0-or-later).

use super::insn;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Differs(&'static str, usize),
    Outside(&'static str, usize),
    Boundary(&'static str, usize),
    Reach(&'static str, usize),
    Overlaps(&'static str, usize),
    Value(String),
    NotNeeded(&'static str),
}

#[derive(Clone, Copy)]
pub struct Image<'a> {
    pub base: usize,
    source: Source<'a>,
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Mapped { size: usize },
    Copy(&'a [u8]),
}

impl<'a> Image<'a> {
    /// # Safety
    /// `size` bytes at `base` must remain mapped and readable for `'a`.
    pub unsafe fn mapped(base: usize, size: usize) -> Image<'a> {
        Image { base, source: Source::Mapped { size } }
    }

    pub fn copy(base: usize, bytes: &'a [u8]) -> Image<'a> {
        Image { base, source: Source::Copy(bytes) }
    }

    pub fn size(&self) -> usize {
        match self.source {
            Source::Mapped { size } => size,
            Source::Copy(b) => b.len(),
        }
    }

    pub fn bytes(&self, at: usize, len: usize) -> Option<&'a [u8]> {
        if at.checked_add(len)? > self.size() {
            return None;
        }
        match self.source {
            Source::Mapped { .. } => {
                Some(unsafe { std::slice::from_raw_parts((self.base + at) as *const u8, len) })
            }
            Source::Copy(b) => Some(&b[at..at + len]),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub what: &'static str,
    pub at: usize,
    pub old: Vec<u8>,
    pub new: Vec<u8>,
    pub code: bool,
}

#[derive(Default, Debug)]
pub struct Plan {
    pub edits: Vec<Edit>,
    pub arena: Vec<u8>,
}

const FAR_JUMP: usize = 14;

/// `jmp [rip+0]; dq target` without clobbering any register.
pub fn far_jump(target: usize) -> [u8; FAR_JUMP] {
    let mut c = [0u8; FAR_JUMP];
    c[..6].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    c[6..].copy_from_slice(&(target as u64).to_le_bytes());
    c
}

pub struct Draft<'a> {
    pub image: Image<'a>,
    arena_at: usize,
    arena: Vec<u8>,
    taken: &'a [Edit],
    edits: Vec<Edit>,
}

impl<'a> Draft<'a> {
    pub fn new(image: Image<'a>, arena_at: usize, plan: &'a Plan) -> Draft<'a> {
        Draft {
            image,
            arena_at,
            arena: plan.arena.clone(),
            taken: &plan.edits,
            edits: Vec::new(),
        }
    }

    pub fn done(self) -> (Vec<Edit>, Vec<u8>) {
        (self.edits, self.arena)
    }

    pub fn relies_on(&self, what: &'static str, at: usize, bytes: &[u8]) -> Result<(), Refused> {
        match self.image.bytes(at, bytes.len()) {
            None => Err(Refused::Outside(what, at)),
            Some(there) if there == bytes => Ok(()),
            Some(_) => Err(Refused::Differs(what, at)),
        }
    }

    fn edit(
        &mut self,
        what: &'static str,
        at: usize,
        old: &[u8],
        new: Vec<u8>,
        code: bool,
    ) -> Result<(), Refused> {
        if old.len() != new.len() {
            return Err(Refused::Boundary(what, at));
        }
        self.relies_on(what, at, old)?;
        if code && !(insn::is_whole(old) && insn::is_whole(&new)) {
            return Err(Refused::Boundary(what, at));
        }
        let end = at + old.len();
        if self
            .taken
            .iter()
            .chain(&self.edits)
            .any(|e| at < e.at + e.old.len() && e.at < end)
        {
            return Err(Refused::Overlaps(what, at));
        }
        self.edits.push(Edit { what, at, old: old.to_vec(), new, code });
        Ok(())
    }

    pub fn code(&mut self, what: &'static str, at: usize, old: &[u8], new: &[u8]) -> Result<(), Refused> {
        let mut new = new.to_vec();
        if new.len() < old.len() {
            if !ends(&new) {
                return Err(Refused::Boundary(what, at));
            }
            new.resize(old.len(), 0xCC);
        }
        self.edit(what, at, old, new, true)
    }

    pub fn place(&mut self, bytes: &[u8]) -> usize {
        self.arena.resize(self.arena.len().next_multiple_of(16), 0xCC);
        let at = self.arena_at + self.arena.len();
        self.arena.extend_from_slice(bytes);
        at
    }

    pub fn next_place(&self) -> usize {
        self.arena_at + self.arena.len().next_multiple_of(16)
    }

    pub fn rel32(&self, what: &'static str, end: usize, to: usize) -> Result<[u8; 4], Refused> {
        i32::try_from(to as i64 - (self.image.base + end) as i64)
            .map(i32::to_le_bytes)
            .map_err(|_| Refused::Reach(what, end))
    }

    pub fn retarget(&mut self, what: &'static str, at: usize, old: [u8; 5], hook: usize) -> Result<(), Refused> {
        if !matches!(old[0], 0xE8 | 0xE9) {
            return Err(Refused::Boundary(what, at));
        }
        self.relies_on(what, at, &old)?;
        let to = self.place(&far_jump(hook));
        let mut new = vec![old[0]];
        new.extend(self.rel32(what, at + 5, to)?);
        self.edit(what, at, &old, new, true)
    }

    #[allow(dead_code)]
    pub fn replace(&mut self, what: &'static str, at: usize, old: &[u8], hook: usize) -> Result<(), Refused> {
        if old.len() < 5 {
            return Err(Refused::Boundary(what, at));
        }
        let to = self.place(&far_jump(hook));
        let mut new = vec![0xE9];
        new.extend(self.rel32(what, at + 5, to)?);
        self.code(what, at, old, &new)
    }
}

fn ends(code: &[u8]) -> bool {
    let mut at = 0;
    let mut last = false;
    while at < code.len() {
        let Some(i) = insn::decode(&code[at..]) else {
            return false;
        };
        last = i.ends;
        at += i.len;
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: usize = 0x1_4000_0000;
    const ARENA: usize = 0x1_3FFF_0000;

    fn image() -> Vec<u8> {
        let mut b = vec![0xCC; 0x200];
        b[0x10..0x1F].copy_from_slice(&[
            0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x05, 0x40, 0, 0, 0, 0x48, 0x83, 0xC4, 0x28,
        ]);
        b[0x1F] = 0xC3;
        b[0x40..0x45].copy_from_slice(&[0xE8, 0xCB, 0xFF, 0xFF, 0xFF]);
        b
    }

    fn rel(new: &[u8], end: usize) -> usize {
        let d = i32::from_le_bytes(new[1..5].try_into().unwrap());
        (BASE + end).wrapping_add_signed(d as isize)
    }

    #[test]
    fn plan_retargets_a_call_through_the_arena() {
        let bytes = image();
        let plan = Plan::default();
        let mut d = Draft::new(Image::copy(BASE, &bytes), ARENA, &plan);
        d.retarget("call", 0x40, [0xE8, 0xCB, 0xFF, 0xFF, 0xFF], 0x7777).unwrap();
        let (edits, arena) = d.done();
        assert_eq!(edits[0].new[0], 0xE8);
        assert_eq!(rel(&edits[0].new, 0x45), ARENA);
        assert_eq!(arena, far_jump(0x7777));
    }

    #[test]
    fn plan_refuses_mismatches_overlaps_and_out_of_reach() {
        let bytes = image();
        let mut plan = Plan::default();
        plan.edits.push(Edit {
            what: "earlier",
            at: 0x14,
            old: vec![0; 7],
            new: vec![0; 7],
            code: true,
        });
        let image = Image::copy(BASE, &bytes);
        let mut d = Draft::new(image, ARENA, &plan);
        assert_eq!(d.code("x", 0x10, &[0x48, 0x83, 0xEC, 0x20], &[0x90; 4]), Err(Refused::Differs("x", 0x10)));
        assert_eq!(d.code("x", 0x1FF, &[0xCC, 0xCC], &[0xCC, 0xCC]), Err(Refused::Outside("x", 0x1FF)));
        assert_eq!(d.code("x", 0x10, &[0x48, 0x83, 0xEC], &[0x90; 3]), Err(Refused::Boundary("x", 0x10)));
        let old = bytes[0x10..0x1B].to_vec();
        assert_eq!(d.replace("x", 0x10, &old, 1), Err(Refused::Overlaps("x", 0x10)));
        let none = Plan::default();
        let mut d = Draft::new(image, BASE + (1 << 33), &none);
        assert_eq!(d.replace("x", 0x10, &old, 1), Err(Refused::Reach("x", 0x15)));
        assert!(d.done().0.is_empty());
    }
}
