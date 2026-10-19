//! Original scalar deviation ingredient from supplied double amplitudes.
//! No target-amplitude sum, normalization factor or power recipe is derived.

/// Original bound on visited amplitudes, including explicit zeros.
pub const MAX_DEVIATION_AMPLITUDES: usize = 32;
const LAYER_DEVIATION_COEFFICIENT: f64 = 0.2702247831245211;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviationError {
    AmplitudeLimit,
    NonFiniteAmplitude { source_index: usize },
    NonFiniteSquare { source_index: usize },
    NonFiniteAccumulation { source_index: usize },
}

/// Completed immutable scalar metadata; construction allocates no heap memory.
#[derive(Debug, Clone, Copy)]
pub struct DeviationEstimate {
    amplitude_count: usize,
    squared_layer_sum: f64,
    deviation: f64,
}

impl DeviationEstimate {
    /// Cap first, then each original amplitude and its arithmetic in order.
    /// Zero magnitudes still participate in multiplication, square and addition.
    pub fn from_amplitudes(amplitudes: &[f64]) -> Result<Self, DeviationError> {
        if amplitudes.len() > MAX_DEVIATION_AMPLITUDES {
            return Err(DeviationError::AmplitudeLimit);
        }
        let mut squared_layer_sum = 0.0_f64;
        for (source_index, amplitude) in amplitudes.iter().copied().enumerate() {
            if !amplitude.is_finite() {
                return Err(DeviationError::NonFiniteAmplitude { source_index });
            }
            let magnitude = if amplitude == 0.0 {
                0.0
            } else {
                amplitude.abs()
            };
            // A finite magnitude times this positive coefficient below one
            // cannot overflow: its exact result is at most f64::MAX.
            let layer_deviation = LAYER_DEVIATION_COEFFICIENT * magnitude;
            let squared = layer_deviation * layer_deviation;
            if !squared.is_finite() {
                return Err(DeviationError::NonFiniteSquare { source_index });
            }
            let next = squared_layer_sum + squared;
            if !next.is_finite() {
                return Err(DeviationError::NonFiniteAccumulation { source_index });
            }
            squared_layer_sum = next;
        }
        let deviation = squared_layer_sum.sqrt();
        Ok(Self {
            amplitude_count: amplitudes.len(),
            squared_layer_sum,
            deviation,
        })
    }

    pub fn amplitude_count(&self) -> usize {
        self.amplitude_count
    }

    pub fn squared_layer_sum(&self) -> f64 {
        self.squared_layer_sum
    }

    pub fn deviation(&self) -> f64 {
        self.deviation
    }
}
