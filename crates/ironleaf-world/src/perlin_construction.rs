//! Original explicit-provider construction of the scalar sampler.
//!
//! This composes the separately qualified word owner and scalar sampler. It
//! does not choose a world seed, dimension, positional stream or octave recipe.

use crate::{
    java_numeric::RandomError,
    perlin_noise::{NoiseError, PerlinNoise},
    xoroshiro::Xoroshiro128PlusPlus,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerlinConstructionError {
    Random(RandomError),
    Sampler(NoiseError),
}

#[derive(Debug, Clone, Copy)]
pub struct PerlinConstruction {
    pub noise: PerlinNoise,
    /// Core words consumed by the complete successful construction, including
    /// rejected bounded draws and the final bound-one draw.
    pub draws: usize,
}

/// Construct from the explicitly supplied owner using the qualified default
/// offset scale and suffix shuffle. No seed expansion or provider substitution
/// occurs here. Complete rollback and shared finite credits are original policy.
pub fn from_xoroshiro(
    random: &mut Xoroshiro128PlusPlus,
    maximum_draws: usize,
) -> Result<PerlinConstruction, PerlinConstructionError> {
    let mut staged_random = *random;
    let mut remaining_draws = maximum_draws;
    let mut offsets = [0.0_f64; 3];

    for offset in &mut offsets {
        if remaining_draws == 0 {
            return Err(PerlinConstructionError::Random(RandomError::DrawLimit));
        }
        *offset = staged_random.next_double() * 256.0;
        remaining_draws -= 1;
    }

    let mut permutation = std::array::from_fn(|index| index as u8);
    for index in 0..permutation.len() {
        let suffix_length = (permutation.len() - index) as i32;
        let choice = staged_random
            .next_int(suffix_length, remaining_draws)
            .map_err(PerlinConstructionError::Random)?;
        remaining_draws -= choice.draws;
        // The bounded owner returns an unsigned-product result in 0..bound.
        // At index 255 the bound remains one, so this still consumes a draw.
        permutation.swap(index, index + choice.value as usize);
    }

    let noise =
        PerlinNoise::from_parts(permutation, offsets).map_err(PerlinConstructionError::Sampler)?;
    let construction = PerlinConstruction {
        noise,
        draws: maximum_draws - remaining_draws,
    };
    *random = staged_random;
    Ok(construction)
}
