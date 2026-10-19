//! Independently authored Java SE 25 Random/Math numeric primitives.
//! Public specification exposure and original resource policy: M16_GENERATION.md.
//! Fixed-draw floating extension: INTEGRATED_WORLDGEN_REFERENCE.md.

const MULTIPLIER: u64 = 0x5deece66d;
const MASK: u64 = (1 << 48) - 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericError {
    DivisionByZero,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RandomError {
    InvalidBits,
    InvalidBound,
    DrawLimit,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomDraw {
    pub value: i32,
    pub draws: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JavaRandom48 {
    state: u64,
}
impl JavaRandom48 {
    pub fn new(seed: i64) -> Self {
        Self {
            state: ((seed as u64) ^ MULTIPLIER) & MASK,
        }
    }
    pub fn state(&self) -> u64 {
        self.state
    }

    fn advance(&mut self, bits: u8) -> u32 {
        self.state = self.state.wrapping_mul(MULTIPLIER).wrapping_add(11) & MASK;
        (self.state >> (48 - bits)) as u32
    }
    pub fn next_bits(&mut self, bits: u8) -> Result<u32, RandomError> {
        if !(1..=32).contains(&bits) {
            return Err(RandomError::InvalidBits);
        }
        Ok(self.advance(bits))
    }
    /// Original draw cap: all failures preserve the caller's PRNG state.
    pub fn next_int(
        &mut self,
        bound: i32,
        maximum_draws: usize,
    ) -> Result<RandomDraw, RandomError> {
        if bound <= 0 {
            return Err(RandomError::InvalidBound);
        }
        let mut staged = *self;
        let cutoff = ((1u64 << 31) / bound as u64) * bound as u64;
        for attempt in 0..maximum_draws {
            let bits = staged.advance(31) as i32;
            let value = if (bound as u32).is_power_of_two() {
                ((i64::from(bound) * i64::from(bits)) >> 31) as i32
            } else {
                // Equivalent accepted domain: discard the incomplete final
                // residue group rather than emulate signed rejection overflow.
                if bits as u64 >= cutoff {
                    continue;
                }
                bits % bound
            };
            *self = staged;
            return Ok(RandomDraw {
                value,
                draws: attempt + 1,
            });
        }
        Err(RandomError::DrawLimit)
    }
    /// Two fixed draws; both 32-bit words are sign-extended before composition.
    pub fn next_long(&mut self) -> i64 {
        let high = i64::from(self.advance(32) as i32);
        let low = i64::from(self.advance(32) as i32);
        high.wrapping_shl(32).wrapping_add(low)
    }
    /// One fixed draw, scaled exactly by 2^-24 into [0, 1).
    /// This Java SE primitive does not establish any game's random-stream use.
    pub fn next_float(&mut self) -> f32 {
        self.advance(24) as f32 / 16_777_216.0_f32
    }
    /// Two fixed draws in order: 26 high bits, then 27 low bits.
    /// The combined integer is at most 2^53-1 and exactly representable as f64.
    pub fn next_double(&mut self) -> f64 {
        let high = u64::from(self.advance(26));
        let low = u64::from(self.advance(27));
        ((high << 27) + low) as f64 / 9_007_199_254_740_992.0_f64
    }
}

pub fn floor_div(x: i32, y: i32) -> Result<i32, NumericError> {
    if y == 0 {
        return Err(NumericError::DivisionByZero);
    }
    if x == i32::MIN && y == -1 {
        return Ok(i32::MIN);
    }
    let quotient = x / y;
    let remainder = x % y;
    Ok(if remainder != 0 && (x < 0) != (y < 0) {
        quotient - 1
    } else {
        quotient
    })
}
pub fn floor_mod(x: i32, y: i32) -> Result<i32, NumericError> {
    let quotient = floor_div(x, y)?;
    Ok(x.wrapping_sub(quotient.wrapping_mul(y)))
}
