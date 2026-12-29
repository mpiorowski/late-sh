//! What static looks like. A cell of noise is worked out from where it is
//! and the step of the shimmer, so a stopped clock holds it still.

/// The characters static is made of. A drawing may use some of them, but
/// nothing else moves and glares like this.
const SPECKS: [char; 9] = ['░', '▒', '▓', '▚', '▞', '▖', '▗', '▘', '▝'];

/// A number for a cell, the same every time it is asked for.
pub(super) fn roll(x: u16, y: u16, seed: u64) -> u64 {
    let mut n = seed
        ^ (u64::from(x) + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (u64::from(y) + 1).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    n ^= n >> 30;
    n = n.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    n ^= n >> 27;
    n = n.wrapping_mul(0x94d0_49bb_1331_11eb);
    n ^ (n >> 31)
}

/// Whether a cell is one of `share` in a hundred.
pub(super) fn falls(roll: u64, share: u8) -> bool {
    roll % 100 < u64::from(share)
}

/// Which speck a cell of noise shows, and how bright it is, 0 to 1.
pub(super) fn speck(roll: u64) -> (char, f32) {
    let ch = SPECKS[(roll >> 8) as usize % SPECKS.len()];
    (ch, ((roll >> 16) % 100) as f32 / 100.0)
}
