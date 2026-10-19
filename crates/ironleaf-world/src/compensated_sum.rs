//! Original bounded scalar compensation from explicitly ordered finite values.
//! This does not select a stream traversal or a target-amplitude recipe.

/// Original input cap; every value, including either signed zero, counts.
pub const MAX_VALUES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompensatedSumError {
    Capacity,
    NonFiniteValue { index: usize },
}

/// Completed immutable metadata; intermediate IEEE overflow is retained.
#[derive(Debug, Clone, Copy)]
pub struct CompensatedSum {
    count: usize,
    primary: f64,
    correction: f64,
    simple_sum: f64,
    value: f64,
}

impl CompensatedSum {
    /// Capacity is checked first, then each input before its local update.
    /// Arithmetic overflow is diagnostic output rather than an input refusal.
    pub fn from_values(values: &[f64]) -> Result<Self, CompensatedSumError> {
        if values.len() > MAX_VALUES {
            return Err(CompensatedSumError::Capacity);
        }
        let mut primary = 0.0_f64;
        let mut correction = 0.0_f64;
        let mut simple_sum = 0.0_f64;
        for (index, input) in values.iter().copied().enumerate() {
            if !input.is_finite() {
                return Err(CompensatedSumError::NonFiniteValue { index });
            }
            let adjusted = input - correction;
            let next_primary = primary + adjusted;
            let residual_high = next_primary - primary;
            let next_correction = residual_high - adjusted;
            correction = next_correction;
            primary = next_primary;
            simple_sum += input;
        }
        let candidate = primary - correction;
        let value = if candidate.is_nan() && simple_sum.is_infinite() {
            simple_sum
        } else {
            candidate
        };
        Ok(Self {
            count: values.len(),
            primary,
            correction,
            simple_sum,
            value,
        })
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn primary(&self) -> f64 {
        self.primary
    }

    pub fn correction(&self) -> f64 {
        self.correction
    }

    pub fn simple_sum(&self) -> f64 {
        self.simple_sum
    }

    pub fn value(&self) -> f64 {
        self.value
    }
}
