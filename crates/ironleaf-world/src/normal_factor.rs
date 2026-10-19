//! Modern scalar factor arithmetic with an explicitly supplied target amplitude.
//! This component does not derive that target through a stream reduction.

use crate::normal_deviation::DeviationEstimate;

const TARGET_DEVIATION_COEFFICIENT: f64 = 0.3333333333333333;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactorError {
    NonFiniteTargetAmplitude,
    NonFiniteFactor,
}

/// Completed immutable metadata, independent of sampler or random state.
#[derive(Debug, Clone, Copy)]
pub struct SuppliedTargetFactor {
    input_deviation: f64,
    target_amplitude: f64,
    factor: f64,
}

impl SuppliedTargetFactor {
    /// The original finite-target admission applies even to zero deviation.
    pub fn from_estimate(
        estimate: &DeviationEstimate,
        target_amplitude: f64,
    ) -> Result<Self, FactorError> {
        if !target_amplitude.is_finite() {
            return Err(FactorError::NonFiniteTargetAmplitude);
        }
        let input_deviation = estimate.deviation();
        let factor = if input_deviation == 0.0 {
            0.0
        } else {
            // The completed estimate makes this denominator positive finite.
            let input_sum_deviation = input_deviation * 2.0_f64.sqrt();
            let target_deviation = target_amplitude * TARGET_DEVIATION_COEFFICIENT;
            let factor = target_deviation / input_sum_deviation;
            if !factor.is_finite() {
                return Err(FactorError::NonFiniteFactor);
            }
            factor
        };
        Ok(Self {
            input_deviation,
            target_amplitude,
            factor,
        })
    }

    pub fn input_deviation(&self) -> f64 {
        self.input_deviation
    }

    pub fn target_amplitude(&self) -> f64 {
        self.target_amplitude
    }

    pub fn factor(&self) -> f64 {
        self.factor
    }
}
