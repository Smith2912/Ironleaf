//! Original deterministic word arithmetic from pinned finite 26.3 facts.
//!
//! This is a numeric owner, not a worldgen stream selector or full random-source
//! framework. See ORIGINAL_XOROSHIRO_FOUNDATION.md for provenance and limits.
use crate::java_numeric::{RandomDraw, RandomError};

const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;
const SILVER: u64 = 0x6a09_e667_f3bc_c909;

/// Deterministic 64-bit mixing, with unsigned shifts and wrapping products.
#[inline]
pub fn mix_stafford13(word: u64) -> u64 {
    let first = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let second = (first ^ (first >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    second ^ (second >> 31)
}

/// Low/high mixed words from an explicitly supplied signed seed bit pattern.
/// This does not select a dimension, generator, positional or string seed route.
#[inline]
pub fn mixed_seed(seed: i64) -> [u64; 2] {
    let low = (seed as u64) ^ SILVER;
    let high = low.wrapping_add(GOLDEN);
    [mix_stafford13(low), mix_stafford13(high)]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xoroshiro128PlusPlus {
    words: [u64; 2],
}

impl Xoroshiro128PlusPlus {
    /// Explicit low/high state. Only the all-zero pair is normalized.
    #[inline]
    pub fn from_state(low: u64, high: u64) -> Self {
        Self {
            words: if low == 0 && high == 0 {
                [GOLDEN, SILVER]
            } else {
                [low, high]
            },
        }
    }

    /// Mixed seed expansion is separate from direct state construction.
    #[inline]
    pub fn from_seed(seed: i64) -> Self {
        let [low, high] = mixed_seed(seed);
        Self::from_state(low, high)
    }

    pub fn state(&self) -> [u64; 2] {
        self.words
    }

    /// One exact core step; result uses both original words before transition.
    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let [low, high] = self.words;
        let output = low.wrapping_add(high).rotate_left(17).wrapping_add(low);
        let combined = low ^ high;
        self.words = [
            low.rotate_left(49) ^ combined ^ combined.wrapping_shl(21),
            combined.rotate_left(28),
        ];
        output
    }

    /// One word interpreted as a signed 64-bit bit pattern.
    #[inline]
    pub fn next_long(&mut self) -> i64 {
        self.next_u64() as i64
    }

    /// One word's low 32 bits, rather than JavaRandom48's high-bit policy.
    pub fn next_i32(&mut self) -> i32 {
        self.next_u64() as u32 as i32
    }

    /// One complete core word per call; there is no shared cached word.
    pub fn next_boolean(&mut self) -> bool {
        self.next_u64() & 1 != 0
    }

    /// One word's high 24 bits, scaled exactly into [0,1).
    #[inline]
    pub fn next_float(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 * (1.0_f32 / 16_777_216.0_f32)
    }

    /// One word's high 53 bits; this deliberately does not use two 48-bit draws.
    #[inline]
    pub fn next_double(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0_f64 / 9_007_199_254_740_992.0_f64)
    }

    /// Qualified unsigned 32-bit multiply/rejection, with an original draw cap.
    /// Invalid bounds and exhausted credits preserve the complete caller state.
    /// A successful bound 1 still consumes one whole core word.
    #[inline]
    pub fn next_int(
        &mut self,
        bound: i32,
        maximum_draws: usize,
    ) -> Result<RandomDraw, RandomError> {
        if bound <= 0 {
            return Err(RandomError::InvalidBound);
        }
        let bound = bound as u32;
        let threshold = bound.wrapping_neg() % bound;
        let mut staged = *self;
        for attempt in 0..maximum_draws {
            let sample = staged.next_u64() as u32;
            let product = u64::from(sample) * u64::from(bound);
            if (product as u32) < threshold {
                continue;
            }
            *self = staged;
            return Ok(RandomDraw {
                value: (product >> 32) as i32,
                draws: attempt + 1,
            });
        }
        Err(RandomError::DrawLimit)
    }

    /// Two consecutive parent words become child low/high directly, without
    /// another 64-bit seed expansion. The child's zero-pair normalization applies.
    pub fn fork(&mut self) -> Self {
        let low = self.next_u64();
        let high = self.next_u64();
        Self::from_state(low, high)
    }
}
