//! Original bounded initial-frequency recipe for an unadjusted amplitude plan.
//! No optional amplitude adjustment, target reduction or sampler is constructed.

use crate::amplitude_plan::{AmplitudePlan, AmplitudePlanError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterPlanError {
    BaseOctaveRange,
    Plan(AmplitudePlanError),
}

/// Admit the original base subset before delegating all existing plan checks.
pub fn from_bounded_base_octave(
    initial_amplitude: f64,
    base_octave: i32,
    original_count: usize,
    modifiers: &[f64],
) -> Result<AmplitudePlan, ParameterPlanError> {
    if !(-32..=0).contains(&base_octave) {
        return Err(ParameterPlanError::BaseOctaveRange);
    }
    // The admitted biased exponent is 991..=1023, so this cast is exact.
    // Zero sign/fraction bits give the positive normal value 2^base_octave.
    let biased_exponent = (1023 + base_octave) as u64;
    let frequency = f64::from_bits(biased_exponent << 52);
    AmplitudePlan::from_unadjusted(
        frequency,
        initial_amplitude,
        base_octave,
        original_count,
        modifiers,
    )
    .map_err(ParameterPlanError::Plan)
}
