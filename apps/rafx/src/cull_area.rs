//! The area in which the title draws nearby things at full detail keeps still while the camera
//! does: its far corners are worked out in double precision.
//!
//! `RAFX_CULL_AREA=0` keeps the title's far points.
//!
//! Ported from PengVIn 0.3.2 by joshdude via Bedrock (`apps/larp/src/cull_area.rs`, GPL-3.0-or-later).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use crate::sites::{self, Site};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| sites::env_on("RAFX_CULL_AREA"))
}

const CORNER: Site = (
    0x55c_a220,
    &[
        0x48, 0x81, 0xec, 0x88, 0x00, 0x00, 0x00, 0xc5, 0x78, 0x29, 0x6c, 0x24, 0x70, 0xc5, 0x78,
        0x29, 0x64, 0x24, 0x60, 0xc5, 0x78, 0x29, 0x5c, 0x24, 0x50, 0xc5, 0x78, 0x29, 0x54, 0x24,
        0x40, 0xc5, 0x78, 0x29, 0x4c, 0x24, 0x30, 0xc5, 0x78, 0x29, 0x44, 0x24, 0x20, 0xc5, 0xf8,
        0x29, 0x7c, 0x24, 0x10, 0xc5, 0xf8, 0x29, 0x34, 0x24, 0xc5, 0xf8, 0x28, 0xa9, 0x90, 0x00,
        0x00, 0x00, 0xc4, 0xe2, 0x79, 0x18, 0x41, 0x44, 0xc5, 0x78, 0x28, 0x81, 0xb0, 0x00, 0x00,
        0x00, 0xc4, 0x62, 0x79, 0x18, 0x49, 0x4c, 0xc5, 0xf8, 0x28, 0xb1, 0x80, 0x00, 0x00, 0x00,
        0xc4, 0xe2, 0x79, 0x18, 0x59, 0x40, 0xc5, 0xf8, 0x28, 0xb9, 0xa0, 0x00, 0x00, 0x00,
    ],
);

const CALLS: [(usize, [u8; 5]); 8] = [
    (0xa1_c6c9, [0xe8, 0x52, 0xdb, 0xba, 0x04]),
    (0xa1_c6e6, [0xe8, 0x35, 0xdb, 0xba, 0x04]),
    (0xa1_c703, [0xe8, 0x18, 0xdb, 0xba, 0x04]),
    (0xa1_c720, [0xe8, 0xfb, 0xda, 0xba, 0x04]),
    (0xa1_c8ab, [0xe8, 0x70, 0xd9, 0xba, 0x04]),
    (0xa1_c8cd, [0xe8, 0x4e, 0xd9, 0xba, 0x04]),
    (0xa1_c8ef, [0xe8, 0x2c, 0xd9, 0xba, 0x04]),
    (0xa1_c914, [0xe8, 0x07, 0xd9, 0xba, 0x04]),
];

const CAMERA: usize = 0x40;
const PROJECTION: usize = 0x80;
const VIEWPORT: usize = 0x200;

type Corner = unsafe extern "system" fn(*const u8, f32, f32, *mut [f32; 4], *mut [f32; 4]);

static TITLE: AtomicUsize = AtomicUsize::new(0);

/// # Safety
/// The image for `hash`, of `size` bytes, is mapped at `base` for as long as the process lives,
/// and no title thread runs yet.
pub unsafe fn install(hash: &str, base: usize, size: usize) -> Result<(), String> {
    if !on() {
        return Ok(());
    }
    if hash != BUILD {
        tracing::warn!("hook: the cull area's far corners stay the title's: not the build it knows");
        return Ok(());
    }
    let calls = CALLS.iter().map(|(at, bytes)| -> Site { (*at, bytes) });
    // SAFETY: the caller's.
    if let Some(at) = unsafe { sites::unlike(base, size, calls.chain([CORNER])) } {
        tracing::warn!(
            "hook: the cull area's far corners stay the title's: other bytes at title+{at:x}"
        );
        return Ok(());
    }
    TITLE.store(base + CORNER.0, Relaxed);
    for (at, bytes) in CALLS {
        // SAFETY: a direct call of the title's function, compared above; the hook has its signature.
        if let Err(error) = unsafe { rafx_loader::call_site(base + at, &bytes, corner as *const () as usize) } {
            tracing::warn!(
                %error,
                "hook: the cull area's far corners from title+{at:x} on stay the title's"
            );
            return Ok(());
        }
    }
    tracing::info!("hook: the cull area's far corners are worked out in double precision (8 calls)");
    Ok(())
}

unsafe extern "system" fn corner(
    slot: *const u8,
    x: f32,
    y: f32,
    near: *mut [f32; 4],
    far: *mut [f32; 4],
) {
    // SAFETY: the title's function, stored before a call could come here, with its caller's arguments.
    unsafe { std::mem::transmute::<usize, Corner>(TITLE.load(Relaxed))(slot, x, y, near, far) };
    // SAFETY: the slot the function just read its matrices from.
    let matrix = |at: usize| unsafe { slot.add(at).cast::<[f32; 16]>().read_unaligned() };
    if let Some(point) = far_point(&matrix(CAMERA), &matrix(PROJECTION), &matrix(VIEWPORT), x, y) {
        // SAFETY: the point the function just wrote.
        unsafe { far.write_unaligned(point) };
    }
}

type Matrix = [[f64; 4]; 4];

fn widened(m: &[f32; 16]) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| f64::from(m[r * 4 + c])))
}

fn product(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}

fn inverse(m: &Matrix) -> Option<Matrix> {
    let mut a = *m;
    let mut inv: Matrix =
        std::array::from_fn(|r| std::array::from_fn(|c| if r == c { 1.0 } else { 0.0 }));
    for col in 0..4 {
        let pivot = (col..4).max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))?;
        a.swap(pivot, col);
        inv.swap(pivot, col);
        let d = a[col][col];
        if d == 0.0 || !d.is_finite() {
            return None;
        }
        for c in 0..4 {
            a[col][c] /= d;
            inv[col][c] /= d;
        }
        for r in (0..4).filter(|&r| r != col) {
            let k = a[r][col];
            for c in 0..4 {
                a[r][c] -= k * a[col][c];
                inv[r][c] -= k * inv[col][c];
            }
        }
    }
    Some(inv)
}

fn far_point(
    camera: &[f32; 16],
    projection: &[f32; 16],
    viewport: &[f32; 16],
    x: f32,
    y: f32,
) -> Option<[f32; 4]> {
    let to_viewport = product(&product(&widened(camera), &widened(projection)), &widened(viewport));
    let from_viewport = inverse(&to_viewport)?;
    let at = [f64::from(x), f64::from(y), 1.0, 1.0];
    let h: [f64; 4] = std::array::from_fn(|c| (0..4).map(|k| at[k] * from_viewport[k][c]).sum());
    let point = [
        (h[0] / h[3]) as f32,
        (h[1] / h[3]) as f32,
        (h[2] / h[3]) as f32,
        1.0,
    ];
    point.iter().all(|v| v.is_finite()).then_some(point)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title_like(c: [f32; 3], jitter: [f32; 2]) -> ([f32; 16], [f32; 16], [f32; 16]) {
        let camera = [
            0.0, 1.0, 0.0, 0.0,
            -1.0, 0.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            c[1], -c[0], -c[2], 1.0,
        ];
        let projection = [
            1.218_750_1, 0.0, 0.0, 0.0,
            0.0, 2.166_667, 0.0, 0.0,
            jitter[0], jitter[1], -1.000_005, -1.0,
            0.0, 0.0, -0.050_000_25, 0.0,
        ];
        let viewport = [
            208.0, 0.0, 0.0, 0.0,
            0.0, -120.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            208.0, 120.0, 0.0, 1.0,
        ];
        (camera, projection, viewport)
    }

    const CORNERS: [([f32; 2], [f64; 2]); 4] = [
        ([0.0, 0.0], [-1.0, 1.0]),
        ([416.0, 0.0], [1.0, 1.0]),
        ([416.0, 240.0], [1.0, -1.0]),
        ([0.0, 240.0], [-1.0, -1.0]),
    ];

    fn exact(c: [f32; 3], jitter: [f32; 2], ndc: [f64; 2]) -> [f64; 3] {
        let (_, projection, _) = title_like(c, jitter);
        let p = |i: usize| f64::from(projection[i]);
        let z = p(14) / (p(11) - p(10));
        let seen = |axis: usize| (ndc[axis] * z * p(11) - z * f64::from(jitter[axis])) / p(axis * 5);
        [
            f64::from(c[0]) + seen(1),
            f64::from(c[1]) - seen(0),
            f64::from(c[2]) + z,
        ]
    }

    fn off(got: [f32; 4], want: [f64; 3]) -> f64 {
        (0..3)
            .map(|k| (f64::from(got[k]) - want[k]).powi(2))
            .sum::<f64>()
            .sqrt()
    }

    const PLACE: [f32; 3] = [-3805.496, -6096.4756, 2592.5566];

    #[test]
    fn far_corners_lie_on_the_far_plane_through_the_viewport_corners() {
        for jitter in [[0.0, 0.0], [0.0007, -0.0011]] {
            let (camera, projection, viewport) = title_like(PLACE, jitter);
            for ([x, y], ndc) in CORNERS {
                let got = far_point(&camera, &projection, &viewport, x, y).expect("an invertible view");
                assert!(off(got, exact(PLACE, jitter, ndc)) < 0.02, "{x} {y}: {got:?}");
                assert_eq!(got[3], 1.0);
            }
        }
    }

    #[test]
    fn a_view_with_no_inverse_leaves_the_titles_point() {
        let (camera, projection, _) = title_like(PLACE, [0.0; 2]);
        assert_eq!(far_point(&camera, &projection, &[0.0; 16], 0.0, 0.0), None);
        assert_eq!(far_point(&camera, &[f32::NAN; 16], &camera, 0.0, 0.0), None);
    }
}
