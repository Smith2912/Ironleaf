//! Original explicit coordinate and positional-factory arithmetic.
//!
//! This does not select world streams or implement name/string hashing. See
//! ORIGINAL_POSITIONAL_RANDOM.md for the pinned facts and coverage limits.
use crate::xoroshiro::Xoroshiro128PlusPlus;

/// A signed coordinate word; X multiplication wraps before its widening.
#[inline]
pub fn coordinate_seed(x: i32, y: i32, z: i32) -> i64 {
    let x_contribution = i64::from(x.wrapping_mul(3_129_871));
    let z_contribution = i64::from(z).wrapping_mul(116_129_781);
    let combined = x_contribution ^ z_contribution ^ i64::from(y);
    let quadratic = combined.wrapping_mul(combined).wrapping_mul(42_317_861);
    quadratic.wrapping_add(combined.wrapping_mul(11)) >> 16
}

/// Immutable supplied factory words, distinct from a normalized child state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PositionalXoroshiro {
    words: [u64; 2],
}

impl PositionalXoroshiro {
    /// Store both raw words, including an all-zero pair.
    pub const fn from_state(low: u64, high: u64) -> Self {
        Self { words: [low, high] }
    }

    pub const fn state(&self) -> [u64; 2] {
        self.words
    }

    /// Consume exactly two consecutive parent words in low/high order.
    pub fn fork_from(parent: &mut Xoroshiro128PlusPlus) -> Self {
        let low = parent.next_u64();
        let high = parent.next_u64();
        Self::from_state(low, high)
    }

    /// Derive a direct child; coordinate mixing changes only the low word.
    #[inline]
    pub fn at(&self, x: i32, y: i32, z: i32) -> Xoroshiro128PlusPlus {
        let [low, high] = self.words;
        Xoroshiro128PlusPlus::from_state(low ^ (coordinate_seed(x, y, z) as u64), high)
    }

    /// XOR one supplied seed into each word, without mixed-seed expansion.
    pub fn for_seed(&self, seed: i64) -> Xoroshiro128PlusPlus {
        let [low, high] = self.words;
        let seed = seed as u64;
        Xoroshiro128PlusPlus::from_state(low ^ seed, high ^ seed)
    }
}
