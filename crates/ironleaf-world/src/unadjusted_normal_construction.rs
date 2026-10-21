//! Original bounded composition of generated octave names and existing owners.
//! The supplied parent route is explicit. It selects no world stream or terrain.
//! Transactional caller state/credits are original Rust policy, not Java failure
//! semantics. See NAMED_UNADJUSTED_NORMAL_CONSTRUCTION-20261021.md.

use crate::{
    amplitude_plan::MAX_AMPLITUDE_SLOTS,
    named_octave_seed::{OctaveIndex, OctaveIndexError},
    perlin_construction::{self, PerlinConstructionError},
    perlin_noise::PerlinNoise,
    positional_random::PositionalXoroshiro,
    unadjusted_normal_sampler::{SamplerError, SuppliedPerlinPair, UnadjustedNormalSampler},
    unadjusted_normalization::UnadjustedNormalizationPlan,
    xoroshiro::Xoroshiro128PlusPlus,
};

const _: [(); 32] = [(); MAX_AMPLITUDE_SLOTS];

/// Remaining independent credits. Failure preserves every field exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstructionCredits {
    pub parent_draws: usize,
    pub child_draws: usize,
    pub named_hashes: usize,
}

/// Actual successful work. Rejected bounded words and bound-one draws count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstructionUsage {
    pub parent_draws: usize,
    pub child_draws: usize,
    pub named_hashes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerlinSide {
    First,
    Second,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstructionError {
    RecordLimit,
    MissingRecord {
        retained_index: usize,
    },
    OctaveDomain {
        retained_index: usize,
        source: OctaveIndexError,
    },
    NamedHashLimit {
        required: usize,
        available: usize,
    },
    ParentDrawLimit {
        required: usize,
        available: usize,
    },
    AllocationCapacity,
    Perlin {
        retained_index: usize,
        side: PerlinSide,
        source: PerlinConstructionError,
    },
    Sampler(SamplerError),
    CreditAccounting,
}

#[derive(Debug, Clone)]
pub struct NormalConstruction {
    pub sampler: UnadjustedNormalSampler,
    pub consumed: ConstructionUsage,
}

/// Admit all record domains, then the whole name budget, then four parent
/// words. Reserve at most32 heap pairs. Both factories precede the retained loop;
/// first named child/Perlin completes before the second for each source slot.
/// Parent and all credits publish only after the final sampler succeeds.
pub fn from_plan_xoroshiro(
    plan: &UnadjustedNormalizationPlan,
    parent: &mut Xoroshiro128PlusPlus,
    credits: &mut ConstructionCredits,
) -> Result<NormalConstruction, ConstructionError> {
    let amplitudes = plan.amplitude_plan();
    let count = amplitudes.record_count();
    if count > MAX_AMPLITUDE_SLOTS {
        return Err(ConstructionError::RecordLimit);
    }
    for retained_index in 0..count {
        let record = amplitudes
            .record(retained_index)
            .ok_or(ConstructionError::MissingRecord { retained_index })?;
        OctaveIndex::new(record.octave_index()).map_err(|source| {
            ConstructionError::OctaveDomain {
                retained_index,
                source,
            }
        })?;
    }
    let required_hashes = count * 2;
    if credits.named_hashes < required_hashes {
        return Err(ConstructionError::NamedHashLimit {
            required: required_hashes,
            available: credits.named_hashes,
        });
    }
    if credits.parent_draws < 4 {
        return Err(ConstructionError::ParentDrawLimit {
            required: 4,
            available: credits.parent_draws,
        });
    }
    let mut pairs = Vec::new();
    pairs
        .try_reserve_exact(count)
        .map_err(|_| ConstructionError::AllocationCapacity)?;
    let mut staged_parent = *parent;
    let mut staged_credits = *credits;
    let first_factory = PositionalXoroshiro::fork_from(&mut staged_parent);
    let second_factory = PositionalXoroshiro::fork_from(&mut staged_parent);
    staged_credits.parent_draws -= 4;
    for retained_index in 0..count {
        let record = amplitudes
            .record(retained_index)
            .ok_or(ConstructionError::MissingRecord { retained_index })?;
        let octave = OctaveIndex::new(record.octave_index()).map_err(|source| {
            ConstructionError::OctaveDomain {
                retained_index,
                source,
            }
        })?;
        let first = perlin_child(
            &first_factory,
            octave,
            retained_index,
            PerlinSide::First,
            &mut staged_credits,
        )?;
        let second = perlin_child(
            &second_factory,
            octave,
            retained_index,
            PerlinSide::Second,
            &mut staged_credits,
        )?;
        pairs.push(SuppliedPerlinPair {
            source_index: record.source_index(),
            first,
            second,
        });
    }
    let sampler =
        UnadjustedNormalSampler::from_plan(plan, &pairs).map_err(ConstructionError::Sampler)?;
    let consumed = ConstructionUsage {
        parent_draws: credits.parent_draws - staged_credits.parent_draws,
        child_draws: credits.child_draws - staged_credits.child_draws,
        named_hashes: credits.named_hashes - staged_credits.named_hashes,
    };
    let completed = NormalConstruction { sampler, consumed };
    *parent = staged_parent;
    *credits = staged_credits;
    Ok(completed)
}

fn perlin_child(
    factory: &PositionalXoroshiro,
    octave: OctaveIndex,
    retained_index: usize,
    side: PerlinSide,
    credits: &mut ConstructionCredits,
) -> Result<PerlinNoise, ConstructionError> {
    // The whole-name admission proves this subtraction; keep a checked refusal
    // for delegated accounting invariants rather than permitting a panic.
    let remaining_hashes = credits
        .named_hashes
        .checked_sub(1)
        .ok_or(ConstructionError::CreditAccounting)?;
    let mut child = octave.child(factory);
    credits.named_hashes = remaining_hashes;
    let built =
        perlin_construction::from_xoroshiro(&mut child, credits.child_draws).map_err(|source| {
            ConstructionError::Perlin {
                retained_index,
                side,
                source,
            }
        })?;
    credits.child_draws = credits
        .child_draws
        .checked_sub(built.draws)
        .ok_or(ConstructionError::CreditAccounting)?;
    Ok(built.noise)
}

#[cfg(test)]
mod tests {
    use super::{ConstructionCredits, PerlinSide, perlin_child};
    use crate::{named_octave_seed::OctaveIndex, positional_random::PositionalXoroshiro};

    #[test]
    fn named_child_accounting_includes_the_final_bound_one_word() -> Result<(), String> {
        // Independent name0 words from the once-generated hashlib fixture.
        let factory =
            PositionalXoroshiro::from_state(0xd507_0808_6cef_4d7c ^ 1, 0x6e16_51ec_c7f4_3309 ^ 2);
        let octave = OctaveIndex::new(0).map_err(|error| format!("{error:?}"))?;
        let mut credits = ConstructionCredits {
            parent_draws: 9,
            child_draws: 259,
            named_hashes: 1,
        };
        let noise = perlin_child(&factory, octave, 0, PerlinSide::First, &mut credits)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(
            credits,
            ConstructionCredits {
                parent_draws: 9,
                child_draws: 0,
                named_hashes: 0
            }
        );
        // Reused original independently derived Perlin(1,2) offset bits.
        assert_eq!(
            noise.parts().1.map(f64::to_bits),
            [
                0x3d98_0000_0000_0000,
                0x3f83_0600_0330_0000,
                0x4038_0acc_0471_8600,
            ]
        );
        Ok(())
    }

    #[test]
    fn named_child_accounting_includes_an_actual_rejected_shuffle_word() -> Result<(), String> {
        // Reuse the qualified inverse-derived child from perlin_construction
        // fixtures. Its bound255 call rejects one word; completion needs260.
        let factory = PositionalXoroshiro::from_state(
            0xd507_0808_6cef_4d7c ^ 0x20c1_c080_0808_0818,
            0x6e16_51ec_c7f4_3309 ^ 0x20c1_c000_8808_1800,
        );
        let octave = OctaveIndex::new(0).map_err(|error| format!("{error:?}"))?;
        let mut credits = ConstructionCredits {
            parent_draws: 11,
            child_draws: 260,
            named_hashes: 1,
        };
        let noise = perlin_child(&factory, octave, 0, PerlinSide::Second, &mut credits)
            .map_err(|error| format!("{error:?}"))?;
        assert_eq!(
            credits,
            ConstructionCredits {
                parent_draws: 11,
                child_draws: 0,
                named_hashes: 0
            }
        );
        assert_eq!(
            noise.parts().1.map(f64::to_bits),
            [
                0x4040_e170_5024_1c44,
                0x4060_84a8_a020_4402,
                0x4021_4002_9020_0440,
            ]
        );
        Ok(())
    }
}
