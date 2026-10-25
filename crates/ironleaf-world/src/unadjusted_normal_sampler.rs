//! Original composition of an immutable bounded normalization plan and explicit
//! retained-order Perlin pairs. No caller factor, new arithmetic, RNG/seed route,
//! legacy/adjusted mode, range, terrain or native G1 linkage is supplied.
use crate::amplitude_plan::{AmplitudeRecord, MAX_AMPLITUDE_SLOTS};
use crate::normal_noise::{
    MAX_NORMAL_OCTAVES, NormalNoiseError, NormalOctave, SuppliedNormalNoise,
};
use crate::perlin_noise::PerlinNoise;
use crate::unadjusted_normalization::UnadjustedNormalizationPlan;

const _: [(); MAX_AMPLITUDE_SLOTS] = [(); MAX_NORMAL_OCTAVES];

/// The original slot index, not retained position or octave index. Metadata binds
/// order only; the caller still owns the provenance/selection of both states.
#[derive(Debug, Clone, Copy)]
pub struct SuppliedPerlinPair {
    pub source_index: usize,
    pub first: PerlinNoise,
    pub second: PerlinNoise,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SamplerError {
    StateLimit,
    PlanLimit,
    StateCount {
        expected: usize,
        actual: usize,
    },
    MissingRecord {
        retained_index: usize,
    },
    StateOrder {
        retained_index: usize,
        expected_source_index: usize,
        actual_source_index: usize,
    },
    AllocationCapacity,
    Noise(NormalNoiseError),
}

/// Completed owned fixed sampler and plan. Neither caller plan nor states are
/// retained mutably. Temporary octave staging is fallible and capped at32.
#[derive(Debug, Clone)]
pub struct UnadjustedNormalSampler {
    plan: UnadjustedNormalizationPlan,
    sampler: SuppliedNormalNoise,
}
impl UnadjustedNormalSampler {
    /// State cap, plan cap, exact retained count, then complete tag/order admission
    /// precede allocation and delegated octave/normal construction. There is no
    /// scalar arithmetic or externally supplied frequency/amplitude/factor here.
    pub fn from_plan(
        plan: &UnadjustedNormalizationPlan,
        states: &[SuppliedPerlinPair],
    ) -> Result<Self, SamplerError> {
        if states.len() > MAX_NORMAL_OCTAVES {
            return Err(SamplerError::StateLimit);
        }
        let count = plan.amplitude_plan().record_count();
        if count > MAX_NORMAL_OCTAVES {
            return Err(SamplerError::PlanLimit);
        }
        if states.len() != count {
            return Err(SamplerError::StateCount {
                expected: count,
                actual: states.len(),
            });
        }
        let mut records: [Option<AmplitudeRecord>; MAX_NORMAL_OCTAVES] = [None; MAX_NORMAL_OCTAVES];
        for (retained_index, pair) in states.iter().enumerate() {
            let record = plan
                .amplitude_plan()
                .record(retained_index)
                .ok_or(SamplerError::MissingRecord { retained_index })?;
            if pair.source_index != record.source_index() {
                return Err(SamplerError::StateOrder {
                    retained_index,
                    expected_source_index: record.source_index(),
                    actual_source_index: pair.source_index,
                });
            }
            records[retained_index] = Some(record);
        }
        let mut octaves = Vec::new();
        octaves
            .try_reserve_exact(count)
            .map_err(|_| SamplerError::AllocationCapacity)?;
        for (retained_index, (record, pair)) in records[..count].iter().zip(states).enumerate() {
            let record = record.ok_or(SamplerError::MissingRecord { retained_index })?;
            let (frequency, amplitude) = record.coefficients();
            octaves.push(
                NormalOctave::new(pair.first, pair.second, frequency, amplitude)
                    .map_err(SamplerError::Noise)?,
            );
        }
        let sampler =
            SuppliedNormalNoise::from_octaves(plan.normalization_factor().factor(), &octaves)
                .map_err(SamplerError::Noise)?;
        Ok(Self {
            plan: plan.clone(),
            sampler,
        })
    }

    pub fn plan(&self) -> &UnadjustedNormalizationPlan {
        &self.plan
    }
    pub fn octave_count(&self) -> usize {
        self.sampler.octave_count()
    }
    pub fn layer_count(&self) -> usize {
        self.sampler.layer_count()
    }
    pub fn layer_coefficients(&self, index: usize) -> Option<(f64, f32)> {
        self.sampler.layer_coefficients(index)
    }
    pub fn sample(&self, point: [f64; 3]) -> Result<f32, NormalNoiseError> {
        self.sampler.sample(point)
    }
    pub fn sample_xz(&self, x: f64, z: f64) -> Result<f32, NormalNoiseError> {
        self.sampler.sample_xz(x, z)
    }
}

impl UnadjustedNormalSampler {
    /// Borrow the already constructed supplied native main sampler unchanged.
    pub fn sample_normal_corners(
        &self,
        position: ironleaf_model::ChunkPos,
        xz_scale: f64,
        y_scale: f64,
        limits: crate::normal_corner_volume::NormalCornerLimits,
    ) -> Result<
        crate::normal_corner_volume::NormalNoiseLattice,
        crate::normal_corner_volume::NormalCornerError,
    > {
        self.sampler
            .sample_normal_corners(position, xz_scale, y_scale, limits)
    }
    /// Raw transposed ShiftB input with the accepted preaccumulation amplitude.
    pub fn sample_shift_b_input(
        &self,
        position: ironleaf_model::ChunkPos,
        limits: crate::normal_corner_volume::NormalCornerLimits,
    ) -> Result<
        crate::normal_corner_volume::NormalNoiseLattice,
        crate::normal_corner_volume::NormalCornerError,
    > {
        self.sampler.sample_shift_b_input(position, limits)
    }
}

impl UnadjustedNormalSampler {
    /// Borrow the existing supplied sampler for the selected Y0 plane.
    pub fn sample_planar_y0(
        &self,
        position: ironleaf_model::ChunkPos,
        xz_scale: f64,
        y_scale: f64,
        limits: crate::normal_corner_volume::NormalCornerLimits,
    ) -> Result<
        crate::normal_corner_volume::NormalNoiseLattice,
        crate::normal_corner_volume::NormalCornerError,
    > {
        self.sampler
            .sample_planar_y0(position, xz_scale, y_scale, limits)
    }
}
