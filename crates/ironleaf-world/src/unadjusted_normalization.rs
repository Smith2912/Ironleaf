//! Original bounded unadjusted constructor composition.
//!
//! The target is derived from this object's own retained amplitude records.
//! Construction reuses the existing parameter, ordered compensated-sum,
//! deviation and factor owners without another numerical implementation.
//! The fixed branch performs no optional initial-amplitude adjustment. It still
//! derives the factor; there is no mode argument or caller-supplied target.
//!
//! Source-free contract: private Ironleaf commit
//! `34fc1d5a9de5792cca73f88027fd62e455664792`,
//! `docs/handoffs/worldgen/G2_CONSTRUCTOR_TEST_CONTRACT-20261020.md`.
//! Its constructor and JDK fact packets retain reference identities/exposure.
//! This original composition does not close G1 concrete collection, Head,
//! mapping or encounter-order links, establish executed Java equivalence, or
//! supply genuine world comparisons. Legacy, adjusted-modern, range, sampler,
//! seed and terrain behavior remain excluded.
//!
//! A legacy mode cannot enter this fixed four-argument API:
//!
//! ```compile_fail,E0061
//! use ironleaf_world::unadjusted_normalization::UnadjustedNormalizationPlan;
//! let legacy = ();
//! let _ = UnadjustedNormalizationPlan::from_bounded_parameters(
//!     1.0, 0, 1, &[], legacy,
//! );
//! ```
//!
//! The optional adjusted-modern branch is excluded in the same way:
//!
//! ```compile_fail,E0061
//! use ironleaf_world::unadjusted_normalization::UnadjustedNormalizationPlan;
//! let modern_adjusted = ();
//! let _ = UnadjustedNormalizationPlan::from_bounded_parameters(
//!     1.0, 0, 1, &[], modern_adjusted,
//! );
//! ```

use crate::amplitude_plan::{AmplitudePlan, MAX_AMPLITUDE_SLOTS};
use crate::compensated_sum::{CompensatedSum, CompensatedSumError, MAX_VALUES};
use crate::normal_deviation::{
    DeviationError, DeviationEstimate, MAX_DEVIATION_AMPLITUDES,
};
use crate::normal_factor::{FactorError, SuppliedTargetFactor};
use crate::unadjusted_parameters::{ParameterPlanError, from_bounded_base_octave};

// Compile-time consistency, with no runtime assertion or new configurable cap.
const _: [(); MAX_AMPLITUDE_SLOTS] = [(); MAX_VALUES];
const _: [(); MAX_AMPLITUDE_SLOTS] = [(); MAX_DEVIATION_AMPLITUDES];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnadjustedNormalizationError {
    Parameters(ParameterPlanError),
    MissingRecord { retained_index: usize },
    Target(CompensatedSumError),
    Deviation(DeviationError),
    Factor(FactorError),
}

/// Completed owned metadata; caller inputs are never retained or mutated.
#[derive(Debug, Clone)]
pub struct UnadjustedNormalizationPlan {
    plan: AmplitudePlan,
    target: CompensatedSum,
    deviation: DeviationEstimate,
    factor: SuppliedTargetFactor,
}

impl UnadjustedNormalizationPlan {
    /// Complete plan admission before target, deviation and factor phases.
    /// Nested target/deviation indices mean retained input positions.
    pub fn from_bounded_parameters(
        initial_amplitude: f64,
        base_octave: i32,
        original_count: usize,
        modifiers: &[f64],
    ) -> Result<Self, UnadjustedNormalizationError> {
        let plan = from_bounded_base_octave(
            initial_amplitude,
            base_octave,
            original_count,
            modifiers,
        )
        .map_err(UnadjustedNormalizationError::Parameters)?;

        let retained_count = plan.record_count();
        let mut amplitudes = [0.0_f64; MAX_AMPLITUDE_SLOTS];
        let mut magnitudes = [0.0_f64; MAX_AMPLITUDE_SLOTS];
        for retained_index in 0..retained_count {
            let record = plan.record(retained_index).ok_or(
                UnadjustedNormalizationError::MissingRecord { retained_index },
            )?;
            let amplitude = record.coefficients().1;
            amplitudes[retained_index] = amplitude;
            magnitudes[retained_index] = if amplitude == 0.0 {
                0.0
            } else {
                amplitude.abs()
            };
        }

        // Retain all target diagnostics; do not hoist finite-factor admission.
        let target = CompensatedSum::from_values(&magnitudes[..retained_count])
            .map_err(UnadjustedNormalizationError::Target)?;
        let deviation = DeviationEstimate::from_amplitudes(&amplitudes[..retained_count])
            .map_err(UnadjustedNormalizationError::Deviation)?;
        let factor = SuppliedTargetFactor::from_estimate(&deviation, target.value())
            .map_err(UnadjustedNormalizationError::Factor)?;

        Ok(Self {
            plan,
            target,
            deviation,
            factor,
        })
    }

    pub fn amplitude_plan(&self) -> &AmplitudePlan {
        &self.plan
    }

    pub fn target_sum(&self) -> CompensatedSum {
        self.target
    }

    pub fn deviation_estimate(&self) -> DeviationEstimate {
        self.deviation
    }

    pub fn normalization_factor(&self) -> SuppliedTargetFactor {
        self.factor
    }
}
