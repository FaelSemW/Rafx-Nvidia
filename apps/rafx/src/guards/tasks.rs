//! A task destroyed while another thread updates it (`RAFX_GUARD_TASKS`).
//!
//! After PengVIn v0.3.2 (joshdude, GPL-3.0-or-later) via Bedrock.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use rafx_loader::DetourError;

const FLAG: usize = 0x6C6_FA55;
const COUNT: usize = 0x712_77D8;
const SET: usize = 0x51E_E620;

const TAKE: usize = 0x51E_E600;
const TAKE_IS: [u8; 5] = [0xB8, 0x01, 0x00, 0x00, 0x00];
const GIVE: usize = 0x509_8920;
const GIVE_IS: [u8; 7] = [0xF0, 0xFF, 0x0D, 0xB1, 0xEE, 0x08, 0x02];
const STEP: usize = 0x20A_6230;
const STEP_IS: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28];
const GRAPH_FLAGS: usize = 0x480;
const ENTER_SKIP: usize = 0x9_3846;
const ENTER_SKIP_IS: [u8; 2] = [0x75, 0x0C];
const ENTER_JUMP: usize = 0x9_384F;
const ENTER_JUMP_IS: [u8; 5] = [0xE9, 0xCC, 0xAD, 0x15, 0x05];
const LEAVE: usize = 0x9_36DF;
const LEAVE_IS: [u8; 5] = [0xE8, 0x3C, 0xAF, 0x15, 0x05];
const SCOPE_LOAD: usize = 0x5BA_6ED7;
const SCOPE_LOAD_IS: [u8; 7] = [0x40, 0x8A, 0x2D, 0x77, 0x8B, 0x0C, 0x01];
const SCOPE_ALWAYS: [u8; 7] = [0x40, 0xB5, 0x01, 0x0F, 0x1F, 0x40, 0x00];
const SCOPE_CALL: usize = 0x5BA_6EE6;
const SCOPE_CALL_IS: [u8; 5] = [0xE8, 0x35, 0x77, 0x64, 0xFF];
const SCOPE_END: usize = 0x5BA_6F78;
const SCOPE_END_CALL: usize = 0x5BA_6F7F;
const SCOPE_END_CALL_IS: [u8; 5] = [0xE8, 0x9C, 0x76, 0x64, 0xFF];

const RELIES_ON: [(usize, &[u8]); 16] = [
    (SET, &[0x88, 0x0D, 0x2F, 0x14, 0xA8, 0x01, 0xC3]),
    (TAKE, &TAKE_IS),
    (
        0x51E_E605,
        &[
            0xF0, 0x0F, 0xC1, 0x05, 0xCB, 0x91, 0xF3, 0x01, 0x85, 0xC0, 0x74, 0x01, 0xC3, 0x31,
            0xC9, 0xE9, 0x07, 0x00, 0x00, 0x00,
        ],
    ),
    (GIVE, &GIVE_IS),
    (0x509_8927, &[0x74, 0x01, 0xC3, 0xB1, 0x01, 0xE9, 0xEF, 0x5C, 0x15, 0x00]),
    (STEP, &STEP_IS),
    (
        0x20A_6236,
        &[
            0x48, 0x89, 0xCF, 0x8B, 0x89, 0x80, 0x04, 0x00, 0x00, 0x89, 0xD6, 0x83, 0xE1, 0x02,
            0xD1, 0xE9, 0x40, 0xF6, 0xC6, 0x02, 0x0F, 0x94, 0xC0, 0x30, 0xC8, 0x75, 0x05, 0xE8,
            0xCA, 0x83, 0x14, 0x03, 0x89, 0xB7, 0x80, 0x04, 0x00, 0x00, 0x48, 0x83, 0xC4, 0x28,
            0x5F, 0x5E, 0xC3,
        ],
    ),
    (0x9_383F, &[0x80, 0x3D, 0x0F, 0xC2, 0xBD, 0x06, 0x01]),
    (ENTER_SKIP, &ENTER_SKIP_IS),
    (0x9_3848, &[0x31, 0xC9, 0x48, 0x83, 0xC4, 0x30, 0x5E]),
    (ENTER_JUMP, &ENTER_JUMP_IS),
    (LEAVE, &LEAVE_IS),
    (SCOPE_LOAD, &SCOPE_LOAD_IS),
    (0x5BA_6EDE, &[0x40, 0x80, 0xFD, 0x01, 0x75, 0x07, 0x31, 0xC9]),
    (SCOPE_CALL, &SCOPE_CALL_IS),
    (
        SCOPE_END,
        &[0x40, 0x84, 0xED, 0x74, 0x07, 0xB1, 0x01, 0xE8, 0x9C, 0x76, 0x64, 0xFF],
    ),
];

struct Held {
    graphs: u32,
    phase: bool,
    people: bool,
    scopes: u32,
}

impl Held {
    fn nobody(&self) -> bool {
        self.graphs == 0 && !self.phase && !self.people && self.scopes == 0
    }
}

static HELD: Mutex<Held> = Mutex::new(Held {
    graphs: 0,
    phase: false,
    people: false,
    scopes: 0,
});
static BASE: AtomicUsize = AtomicUsize::new(0);

static KEPT: AtomicU64 = AtomicU64::new(0);
static UNKNOWN: AtomicU64 = AtomicU64::new(0);

fn change<T>(how: impl FnOnce(&mut Held) -> T) -> T {
    let base = BASE.load(Ordering::Relaxed);
    let mut held = HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let answer = how(&mut held);
    // SAFETY: a byte and an aligned word of the title's data, mapped for as long as it runs.
    unsafe {
        (*((base + COUNT) as *const AtomicU32)).store(held.graphs, Ordering::Release);
        (*((base + FLAG) as *const AtomicU8)).store(held.nobody().into(), Ordering::Release);
    }
    answer
}

extern "system" fn graph_starts() {
    change(|held| held.graphs += 1);
}

extern "system" fn graph_ends() {
    let before = change(|held| {
        let before = (held.graphs, held.phase);
        held.graphs = held.graphs.saturating_sub(1);
        before
    });
    match before {
        (0, _) => {
            if let Some(count) = super::worth_a_line(&UNKNOWN) {
                tracing::warn!(
                    count,
                    "title guard tasks: a graph of jobs ends that never started"
                );
            }
        }
        (1, true) => {
            if let Some(count) = super::worth_a_line(&KEPT) {
                tracing::info!(
                    count,
                    "title guard tasks: a graph of jobs ends while people's tasks are updated, none is destroyed at once"
                );
            }
        }
        _ => {}
    }
}

unsafe extern "system" fn people_step(graph: usize, flags: u32) {
    change(|held| held.people = flags & 3 == 3);
    // SAFETY: by contract.
    unsafe { ((graph + GRAPH_FLAGS) as *mut u32).write(flags) };
}

extern "system" fn phase_starts() {
    change(|held| held.phase = true);
}

extern "system" fn phase_ends() {
    change(|held| held.phase = false);
}

extern "system" fn scope_starts() {
    change(|held| held.scopes += 1);
}

extern "system" fn scope_ends() {
    change(|held| held.scopes = held.scopes.saturating_sub(1));
}

/// # Safety
/// As [`super::install`], for the build the addresses are from.
pub(super) unsafe fn place(base: usize) -> Result<(), DetourError> {
    // SAFETY: the caller's promise; all of it is compared before the first is changed.
    unsafe {
        super::compare(base, &RELIES_ON)?;
        BASE.store(base, Ordering::Relaxed);
        let placed = put(base);
        if placed.is_err() {
            put_back(base)?;
        }
        placed
    }
}

unsafe fn put(base: usize) -> Result<(), DetourError> {
    // SAFETY: whole functions or calls of one, validated before patching.
    unsafe {
        rafx_loader::replace(base + TAKE, &TAKE_IS, graph_starts as *const () as usize)?;
        rafx_loader::replace(base + GIVE, &GIVE_IS, graph_ends as *const () as usize)?;
        rafx_loader::replace(base + STEP, &STEP_IS, people_step as *const () as usize)?;
        rafx_loader::replace(
            base + ENTER_JUMP,
            &ENTER_JUMP_IS,
            phase_starts as *const () as usize,
        )?;
        rafx_loader::patch(base + ENTER_SKIP, &ENTER_SKIP_IS, &[0x90, 0x90])?;
        rafx_loader::call_site(base + LEAVE, &LEAVE_IS, phase_ends as *const () as usize)?;
        rafx_loader::call_site(
            base + SCOPE_CALL,
            &SCOPE_CALL_IS,
            scope_starts as *const () as usize,
        )?;
        rafx_loader::call_site(
            base + SCOPE_END_CALL,
            &SCOPE_END_CALL_IS,
            scope_ends as *const () as usize,
        )?;
        rafx_loader::patch(base + SCOPE_LOAD, &SCOPE_LOAD_IS, &SCOPE_ALWAYS)
    }
}

unsafe fn put_back(base: usize) -> Result<(), DetourError> {
    for (at, bytes) in RELIES_ON {
        // SAFETY: inside the mapped title.
        unsafe {
            let now = std::slice::from_raw_parts((base + at) as *const u8, bytes.len()).to_vec();
            if now != bytes {
                rafx_loader::patch(base + at, &now, bytes)?;
            }
        }
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::super::testing::Image;
    use super::*;
    use std::sync::atomic::Ordering::SeqCst;

    static ALONE: Mutex<()> = Mutex::new(());

    const LEAVES: usize = LEAVE - 4;
    const SCOPE: usize = SCOPE_LOAD - 5;

    struct Title {
        base: usize,
        enters: Image,
    }

    impl Title {
        fn new(base: usize) -> Self {
            let enters = Image::new();
            let mut code = vec![0x56, 0x48, 0x83, 0xEC, 0x30, 0xFF, 0x25, 0, 0, 0, 0];
            code.extend(((base + 0x9_383F) as u64).to_le_bytes());
            enters.write(0, &code);
            Self { base, enters }
        }

        fn flag(&self) -> &AtomicU8 {
            // SAFETY: a byte of the title's test image.
            unsafe { &*((self.base + FLAG) as *const AtomicU8) }
        }

        fn count(&self) -> u32 {
            // SAFETY: as above.
            unsafe { &*((self.base + COUNT) as *const AtomicU32) }.load(SeqCst)
        }

        fn run(&self, at: usize) -> u8 {
            // SAFETY: code of the test's own.
            unsafe { std::mem::transmute::<usize, extern "system" fn()>(self.base + at)() };
            self.flag().load(SeqCst)
        }

        fn enter(&self) -> u8 {
            // SAFETY: as above.
            unsafe { std::mem::transmute::<usize, extern "system" fn()>(self.enters.base())() };
            self.flag().load(SeqCst)
        }

        fn step(&self, graph: &mut [u32; GRAPH_FLAGS / 4 + 1], flags: u32) -> u8 {
            // SAFETY: as above.
            unsafe {
                let step: unsafe extern "system" fn(*mut u32, u32) =
                    std::mem::transmute(self.base + STEP);
                step(graph.as_mut_ptr(), flags);
            }
            assert_eq!(graph[GRAPH_FLAGS / 4], flags);
            self.flag().load(SeqCst)
        }

        fn frame(&self, leave: impl Fn()) -> [u8; 8] {
            let mut graph = [0; GRAPH_FLAGS / 4 + 1];
            self.flag().store(1, SeqCst);
            let start = [
                self.step(&mut graph, 3),
                self.run(TAKE),
                self.step(&mut graph, 0),
                self.enter(),
            ];
            assert_eq!(self.count(), 1);
            let ends = self.run(GIVE);
            assert_eq!(self.count(), 0);
            leave();
            let left = self.flag().load(SeqCst);
            let [a, b, c, d] = start;
            [
                a,
                b,
                c,
                d,
                ends,
                left,
                self.step(&mut graph, 3),
                self.step(&mut graph, 2),
            ]
        }
    }

    fn overlaps(base: usize) -> Title {
        let title = Title::new(base);
        let set = || {
            // SAFETY: the title's own test function.
            unsafe { std::mem::transmute::<usize, extern "system" fn(u8)>(base + SET)(1) }
        };
        assert_eq!(
            title.frame(set),
            [0, 0, 1, 0, 1, 1, 0, 0],
            "tasks may be destroyed in the middle of the first phase"
        );
        // SAFETY: no other thread runs this code.
        unsafe { place(base) }.unwrap();
        for _ in 0..3 {
            assert_eq!(title.frame(|| phase_ends()), [0, 0, 0, 0, 0, 1, 0, 1]);
        }
        title
    }

    static INSIDE: AtomicUsize = AtomicUsize::new(0);
    static SEEN: AtomicU8 = AtomicU8::new(9);

    extern "system" fn inside() {
        // SAFETY: the byte of the test's own image.
        SEEN.store(
            unsafe { &*((INSIDE.load(SeqCst) + FLAG) as *const AtomicU8) }.load(SeqCst),
            SeqCst,
        );
    }

    fn title() -> Image {
        let image = Image::new();
        for (at, bytes) in RELIES_ON {
            image.write(at, bytes);
        }
        image.write(FLAG, &[1]);
        image.write(COUNT, &[0; 4]);
        image.write(0x9_3854, &[0x48, 0x83, 0xC4, 0x30, 0x5E, 0xC3]);
        image.write(LEAVES, &[0x48, 0x83, 0xEC, 0x28]);
        image.write(LEAVE + 5, &[0x48, 0x83, 0xC4, 0x28, 0xC3]);
        image.write(SCOPE, &[0x55, 0x48, 0x83, 0xEC, 0x20]);
        let mut middle = vec![0x48, 0xB8];
        middle.extend((inside as *const () as u64).to_le_bytes());
        middle.extend([0xFF, 0xD0, 0xEB, 0x7F]);
        image.write(SCOPE_CALL + 5, &middle);
        image.write(
            SCOPE_END_CALL + 5,
            &[0x48, 0x83, 0xC4, 0x20, 0x5D, 0xC3],
        );
        image
    }

    #[test]
    fn the_comparisons_name_the_byte_the_count_and_what_sets_it() {
        let named = [
            (SET, 2, 6, FLAG),
            (0x51E_E605, 4, 8, COUNT),
            (0x51E_E605, 16, 20, SET),
            (GIVE, 3, 7, COUNT),
            (0x509_8927, 6, 10, SET),
            (0x20A_6236, 28, 32, SET),
            (0x9_383F, 2, 7, FLAG),
            (ENTER_JUMP, 1, 5, SET),
            (LEAVE, 1, 5, SET),
            (SCOPE_LOAD, 3, 7, FLAG),
            (SCOPE_CALL, 1, 5, SET),
            (SCOPE_END, 8, 12, SET),
        ];
        for (at, distance, end, to) in named {
            let bytes = RELIES_ON.iter().find(|lines| lines.0 == at).unwrap().1;
            let distance = i32::from_le_bytes(bytes[distance..distance + 4].try_into().unwrap());
            assert_eq!((at + end).wrapping_add_signed(distance as isize), to, "{at:#x}");
        }
        assert_eq!(
            (SCOPE_END + 7, &RELIES_ON[15].1[7..]),
            (SCOPE_END_CALL, &SCOPE_END_CALL_IS[..])
        );
    }

    #[test]
    fn no_task_goes_at_once_while_anybody_is_at_work() {
        let _alone = ALONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let image = title();
        INSIDE.store(image.base(), SeqCst);
        let title = overlaps(image.base());

        assert_eq!(
            [title.run(TAKE), title.enter(), title.run(GIVE), title.run(LEAVES)],
            [0, 0, 0, 1]
        );
        assert_eq!(
            [title.run(TAKE), title.enter(), title.run(LEAVES), title.run(GIVE)],
            [0, 0, 0, 1]
        );
        assert_eq!(
            [title.run(TAKE), title.run(TAKE), title.run(GIVE), title.run(GIVE)],
            [0, 0, 0, 1]
        );
        assert_eq!((title.run(GIVE), title.count()), (1, 0));
        assert_eq!((title.run(SCOPE), SEEN.swap(9, SeqCst)), (1, 0));
        assert_eq!([title.enter(), title.run(SCOPE), title.run(LEAVES)], [0, 0, 1]);
        assert_eq!(SEEN.load(SeqCst), 0);

        title.enter();
        std::thread::scope(|scope| {
            let threads = [
                scope.spawn(|| {
                    (0..4000).for_each(|_| assert_eq!([title.run(TAKE), title.run(GIVE)], [0, 0]))
                }),
                scope.spawn(|| (0..4000).for_each(|_| assert_eq!(title.run(SCOPE), 0))),
                scope.spawn(|| {
                    let mut graph = [0; GRAPH_FLAGS / 4 + 1];
                    (0..4000).for_each(|_| {
                        assert_eq!(
                            [3, 0, 3, 2].map(|flags| title.step(&mut graph, flags)),
                            [0; 4]
                        )
                    });
                }),
            ];
            while !threads.iter().all(|thread| thread.is_finished()) {
                assert_eq!(title.flag().load(SeqCst), 0);
            }
        });
        assert_eq!((title.run(LEAVES), title.count()), (1, 0));

        // SAFETY: as in `overlaps`.
        unsafe { put_back(image.base()) }.unwrap();
        for (at, bytes) in RELIES_ON {
            assert_eq!(image.read(at, bytes.len()), bytes, "{at:#x}");
        }
    }

    #[test]
    fn other_bytes_at_any_place_change_nothing() {
        for (other, _) in RELIES_ON {
            let image = title();
            image.write(other, &[0x90]);
            let all = || RELIES_ON.map(|(at, bytes)| image.read(at, bytes.len()));
            let before = all();
            // SAFETY: memory of this test.
            assert!(matches!(
                unsafe { place(image.base()) },
                Err(DetourError::OtherCode(there)) if there == image.base() + other
            ));
            assert_eq!(all(), before);
        }
    }
}
