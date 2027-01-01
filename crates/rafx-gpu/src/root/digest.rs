// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted from QFV (f6cb602).

//! The digest of a DXBC container, for one whose bytes were changed.
//!
//! Matches the translator's container digest (`rafx-shader`) without taking a
//! dependency on `rafx-shader`, so changes here do not invalidate shader caches.

/// Writes the digest of `container` into its header (bytes 4 to 20), over all
/// that follows it. Anything shorter than a header is left alone.
pub(super) fn seal(container: &mut [u8]) {
    if container.len() < 32 {
        return;
    }
    let sum = digest(&container[20..]);
    container[4..20].copy_from_slice(&sum);
}

/// MD5, except the last block begins with the bit count and ends with
/// `2 * bytes + 1`, matching DXBC's custom container digest.
fn digest(data: &[u8]) -> [u8; 16] {
    let (blocks, left) = data.as_chunks::<64>();
    let bits = ((data.len() as u32) << 3).to_le_bytes();
    let mut tail = Vec::with_capacity(128);
    if left.len() < 56 {
        tail.extend(bits);
        tail.extend(left);
        tail.push(0x80);
        tail.resize(60, 0);
    } else {
        tail.extend(left);
        tail.push(0x80);
        tail.resize(64, 0);
        tail.extend(bits);
        tail.resize(124, 0);
    }
    tail.extend(((data.len() as u32) << 1 | 1).to_le_bytes());
    let mut state = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    for block in blocks.iter().chain(tail.as_chunks::<64>().0) {
        md5_block(&mut state, block);
    }
    let mut out = [0; 16];
    for (o, s) in out.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *o = s.to_le_bytes();
    }
    out
}

fn md5_block(state: &mut [u32; 4], block: &[u8; 64]) {
    const TURNS: [u32; 16] = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
    let words = block.as_chunks::<4>().0;
    let [mut a, mut b, mut c, mut d] = *state;
    for i in 0..64 {
        let (mix, word) = match i / 16 {
            0 => ((b & c) | (!b & d), i),
            1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
            2 => (b ^ c ^ d, (3 * i + 5) % 16),
            _ => (c ^ (b | !d), (7 * i) % 16),
        };
        let k = ((i as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32;
        let turned = a
            .wrapping_add(mix)
            .wrapping_add(k)
            .wrapping_add(u32::from_le_bytes(words[word]))
            .rotate_left(TURNS[(i / 16) * 4 + i % 4]);
        (a, b, c, d) = (d, b.wrapping_add(turned), b, c);
    }
    for (s, v) in state.iter_mut().zip([a, b, c, d]) {
        *s = s.wrapping_add(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seals_every_container_length_and_is_idempotent() {
        let mut empty = [0u8; 64];
        empty[0] = 0x80;
        let mut state = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
        md5_block(&mut state, &empty);
        assert_eq!(
            state.map(u32::swap_bytes),
            [0xd41d_8cd9, 0x8f00_b204, 0xe980_0998, 0xecf8_427e]
        );
        let mut seen = std::collections::BTreeSet::new();
        for len in 32..200 {
            let mut c = vec![0x5a; len];
            seal(&mut c);
            assert!(seen.insert(c[4..20].to_vec()), "{len}");
            let once = c.clone();
            seal(&mut c);
            assert_eq!(c, once);
        }
        seal(&mut [0; 31]);
    }
}
